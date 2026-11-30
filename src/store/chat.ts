import { toast } from "sonner";
import { create } from "zustand";
import { api, attempt, errorText } from "@/lib/api";
import type { AppEvent, ApprovalRequest, ChatConfig, Conversation, Decision, Summary } from "@/lib/types";
import { useApp } from "./app";

export interface Streaming {
  id: string;
  model: string;
  content: string;
  thinking: string;
}

export interface Live {
  running: boolean;
  streaming: Streaming | null;
  activeCall: string | null;
  approvals: ApprovalRequest[];
  notice: string | null;
}

export const idle: Live = { running: false, streaming: null, activeCall: null, approvals: [], notice: null };

interface ChatState {
  summaries: Summary[];
  currentId: string | null;
  conversations: Record<string, Conversation>;
  live: Record<string, Live>;
  drafts: Record<string, string>;

  restore: (summaries: Summary[], running: string[], approvals: ApprovalRequest[]) => Promise<void>;
  open: (id: string) => Promise<void>;
  newChat: () => Promise<string | null>;
  remove: (id: string) => Promise<void>;
  rename: (id: string, title: string) => Promise<void>;
  configure: (id: string, config: ChatConfig) => Promise<void>;
  setDraft: (id: string, text: string) => void;
  send: (id: string, text: string) => Promise<boolean>;
  stop: (id: string) => void;
  retry: (id: string) => Promise<void>;
  decide: (request: ApprovalRequest, decision: Decision) => Promise<void>;
  undo: (id: string, changeId: string) => Promise<void>;
  handle: (event: AppEvent) => void;
}

// Streaming text arrives token by token; paint at most once per frame.
const buffered = new Map<string, { messageId: string; content: string; thinking: string }>();
let frame = 0;

export const useChat = create<ChatState>((set, get) => {
  const patchLive = (id: string, change: (live: Live) => Partial<Live>) =>
    set((s) => {
      const live = s.live[id] ?? idle;
      return { live: { ...s.live, [id]: { ...live, ...change(live) } } };
    });

  const patchChat = (id: string, change: (chat: Conversation) => Conversation) =>
    set((s) => {
      const chat = s.conversations[id];
      return chat ? { conversations: { ...s.conversations, [id]: change(chat) } } : {};
    });

  const upsertSummary = (summary: Summary) =>
    set((s) => ({
      summaries: [summary, ...s.summaries.filter((x) => x.id !== summary.id)].sort((a, b) => b.updatedAt - a.updatedAt),
    }));

  const store = (chat: Conversation) =>
    set((s) => ({ conversations: { ...s.conversations, [chat.id]: chat } }));

  const flush = () => {
    frame = 0;
    for (const [id, chunk] of buffered) {
      patchLive(id, (live) =>
        live.streaming?.id === chunk.messageId
          ? {
              streaming: {
                ...live.streaming,
                content: live.streaming.content + chunk.content,
                thinking: live.streaming.thinking + chunk.thinking,
              },
            }
          : {},
      );
    }
    buffered.clear();
  };

  return {
    summaries: [],
    currentId: null,
    conversations: {},
    live: {},
    drafts: {},

    restore: async (summaries, running, approvals) => {
      const live: Record<string, Live> = {};
      for (const id of running) live[id] = { ...idle, running: true };
      for (const request of approvals) {
        const entry = live[request.conversationId] ?? { ...idle, running: true };
        live[request.conversationId] = { ...entry, approvals: [...entry.approvals, request] };
      }
      set({ summaries, live });
      const first = summaries[0];
      if (first) await get().open(first.id);
      else await get().newChat();
    },

    open: async (id) => {
      set({ currentId: id });
      useApp.setState({ view: "chat" });
      const chat = await attempt(api.getConversation(id));
      if (chat) store(chat);
    },

    newChat: async () => {
      const empty = get().summaries.find((s) => s.messageCount === 0 && !get().live[s.id]?.running);
      if (empty) {
        // Reuse the blank chat, refreshed with the current default model.
        await get().open(empty.id);
        const model = useApp.getState().settings.defaultModel;
        if (model) await get().configure(empty.id, { model });
        return empty.id;
      }
      const chat = await attempt(api.createConversation());
      if (!chat) return null;
      store(chat);
      upsertSummary({ id: chat.id, title: chat.title, updatedAt: chat.updatedAt, messageCount: 0 });
      set({ currentId: chat.id });
      useApp.setState({ view: "chat" });
      return chat.id;
    },

    remove: async (id) => {
      try {
        await api.deleteConversation(id);
      } catch (error) {
        toast.error(errorText(error));
        return;
      }
      set((s) => ({ summaries: s.summaries.filter((x) => x.id !== id) }));
      if (get().currentId === id) {
        const next = get().summaries[0];
        if (next) await get().open(next.id);
        else await get().newChat();
      }
    },

    rename: async (id, title) => {
      const summary = await attempt(api.renameConversation(id, title));
      if (summary) {
        upsertSummary(summary);
        patchChat(id, (c) => ({ ...c, title: summary.title }));
      }
    },

    configure: async (id, config) => {
      const chat = await attempt(api.configureConversation(id, config));
      if (!chat) return;
      // Keep newer messages that streamed in while this request was away.
      patchChat(id, (old) => ({ ...chat, messages: old.messages, changes: old.changes }));
    },

    setDraft: (id, text) => set((s) => ({ drafts: { ...s.drafts, [id]: text } })),

    send: async (id, text) => {
      get().setDraft(id, "");
      patchLive(id, () => ({ running: true, notice: null }));
      try {
        await api.sendMessage(id, text);
        return true;
      } catch (error) {
        patchLive(id, () => ({ running: false }));
        get().setDraft(id, text);
        toast.error(errorText(error));
        return false;
      }
    },

    stop: (id) => void attempt(api.stopRun(id)),

    retry: async (id) => {
      const chat = get().conversations[id];
      if (!chat) return;
      const last = chat.messages.map((m) => m.role).lastIndexOf("user");
      try {
        await api.retryMessage(id);
        patchChat(id, (c) => ({ ...c, messages: c.messages.slice(0, last + 1) }));
        // The reply may already have started; fetch the saved state to be exact.
        const fresh = await attempt(api.getConversation(id));
        if (fresh) store(fresh);
      } catch (error) {
        toast.error(errorText(error));
      }
    },

    decide: async (request, decision) => {
      patchLive(request.conversationId, (l) => ({ approvals: l.approvals.filter((a) => a.id !== request.id) }));
      await attempt(api.resolveApproval(request.id, decision));
    },

    undo: async (id, changeId) => {
      const chat = await attempt(api.undoChange(id, changeId));
      if (chat) {
        store(chat);
        toast.success("Change undone");
      }
    },

    handle: (event) => {
      switch (event.type) {
        case "runStarted":
          patchLive(event.conversationId, () => ({ running: true, notice: null }));
          break;
        case "assistantStart":
          patchLive(event.conversationId, () => ({
            streaming: { id: event.messageId, model: event.model, content: "", thinking: "" },
            activeCall: null,
          }));
          break;
        case "delta": {
          let chunk = buffered.get(event.conversationId);
          if (chunk?.messageId !== event.messageId) {
            chunk = { messageId: event.messageId, content: "", thinking: "" };
            buffered.set(event.conversationId, chunk);
          }
          chunk.content += event.content ?? "";
          chunk.thinking += event.thinking ?? "";
          frame ||= requestAnimationFrame(flush);
          break;
        }
        case "assistantDiscard":
          buffered.delete(event.conversationId);
          patchLive(event.conversationId, () => ({ streaming: null }));
          break;
        case "message": {
          const { conversationId: id, message } = event;
          if (get().live[id]?.streaming?.id === message.id) {
            buffered.delete(id);
            patchLive(id, () => ({ streaming: null }));
          }
          if (message.role === "tool") patchLive(id, () => ({ activeCall: null }));
          patchChat(id, (c) => ({
            ...c,
            messages: c.messages.some((m) => m.id === message.id)
              ? c.messages.map((m) => (m.id === message.id ? message : m))
              : [...c.messages, message],
          }));
          break;
        }
        case "toolStart":
          patchLive(event.conversationId, () => ({ activeCall: event.callId }));
          break;
        case "approval":
          patchLive(event.conversationId, (l) => ({
            approvals: [...l.approvals.filter((a) => a.id !== event.request.id), event.request],
          }));
          if (get().currentId !== event.conversationId) {
            toast.info("A chat is waiting for your approval", {
              action: { label: "Open", onClick: () => void get().open(event.conversationId) },
            });
          }
          break;
        case "approvalResolved":
          patchLive(event.conversationId, (l) => ({ approvals: l.approvals.filter((a) => a.id !== event.requestId) }));
          break;
        case "change":
          patchChat(event.conversationId, (c) => ({
            ...c,
            changes: [...c.changes.filter((x) => x.id !== event.change.id), event.change],
          }));
          break;
        case "conversation":
          upsertSummary(event.summary);
          patchChat(event.summary.id, (c) => ({ ...c, title: event.summary.title }));
          break;
        case "notice":
          patchLive(event.conversationId, () => ({ notice: event.text }));
          break;
        case "runFinished":
          buffered.delete(event.conversationId);
          patchLive(event.conversationId, () => ({ running: false, streaming: null, activeCall: null, approvals: [] }));
          if (event.error) toast.error(event.error);
          break;
        case "browserChanged":
          useApp.setState((s) => ({ browserTick: s.browserTick + 1 }));
          break;
        case "download":
          useApp.getState().upsertDownload(event.download);
          break;
      }
    },
  };
});
