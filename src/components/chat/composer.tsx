import { ArrowUp, Sparkles, Square } from "lucide-react";
import { useEffect, useLayoutEffect, useRef, useState } from "react";
import { toast } from "sonner";
import { Button } from "@/components/ui/button";
import type { Conversation, ModelRef } from "@/lib/types";
import { cn } from "@/lib/utils";
import { useApp } from "@/store/app";
import { idle, useChat } from "@/store/chat";
import { ApprovalCard } from "./approval-card";
import { ModelPicker } from "./model-picker";
import { ApprovalMenu, ToolsMenu, WorkspaceMenu } from "./workspace-controls";

export function Composer({ chat }: { chat: Conversation }) {
  const draft = useChat((s) => s.drafts[chat.id] ?? "");
  const live = useChat((s) => s.live[chat.id]) ?? idle;
  const skills = useApp((s) => s.skills);
  const defaultModel = useApp((s) => s.settings.defaultModel);
  const area = useRef<HTMLTextAreaElement>(null);
  const [highlight, setHighlight] = useState(0);
  const [dismissed, setDismissed] = useState(false);
  const model = chat.model ?? defaultModel;

  // `/` at the start suggests skills.
  const typed = /^\/([\w-]*)$/.exec(draft)?.[1];
  const matches =
    typed !== undefined && !dismissed && chat.tools.skills ? skills.filter((s) => s.enabled && s.name.startsWith(typed.toLowerCase())) : [];
  const selected = Math.min(highlight, matches.length - 1);

  useLayoutEffect(() => {
    const el = area.current;
    if (!el) return;
    el.style.height = "auto";
    el.style.height = `${Math.min(el.scrollHeight, 220)}px`;
  }, [draft]);

  useEffect(() => {
    area.current?.focus();
  }, [chat.id]);

  const setDraft = (text: string) => useChat.getState().setDraft(chat.id, text);

  const insertSkill = (name: string) => {
    setDraft(`/${name} `);
    area.current?.focus();
  };

  const pickModel = (next: ModelRef) => {
    void useChat.getState().configure(chat.id, { model: next });
    // New chats start with the model used last.
    void useApp.getState().update((s) => void (s.defaultModel = next));
  };

  const send = () => {
    if (live.running || !draft.trim()) return;
    if (!model) {
      toast.info("Choose a model first", { action: { label: "Get models", onClick: () => useApp.getState().showModels("discover") } });
      return;
    }
    void (async () => {
      if (!chat.model) await useChat.getState().configure(chat.id, { model });
      await useChat.getState().send(chat.id, draft);
    })();
  };

  const approval = live.approvals[0];

  return (
    <div className="mx-auto w-full max-w-3xl shrink-0 px-6 pb-4">
      {approval && (
        <div className="mb-2.5">
          <ApprovalCard key={approval.id} request={approval} waiting={live.approvals.length} />
        </div>
      )}
      <div className="relative rounded-2xl border bg-card shadow-sm transition-shadow focus-within:border-ring/60 focus-within:shadow-md">
        {matches.length > 0 && (
          <div role="listbox" aria-label="Skills" className="absolute inset-x-0 bottom-full z-20 mb-2 max-h-64 overflow-y-auto rounded-xl border bg-popover p-1.5 shadow-lg">
            {matches.map((skill, i) => (
              <button
                type="button"
                role="option"
                aria-selected={i === selected}
                key={skill.id}
                onMouseEnter={() => setHighlight(i)}
                onMouseDown={(e) => e.preventDefault()}
                onClick={() => insertSkill(skill.name)}
                className={cn("flex w-full items-center gap-2.5 rounded-lg px-2.5 py-2 text-left", i === selected && "bg-accent")}
              >
                <Sparkles className="size-3.5 shrink-0 text-brand" />
                <span className="shrink-0 font-mono text-[12.5px]">/{skill.name}</span>
                <span className="truncate text-xs text-muted-foreground">{skill.description}</span>
              </button>
            ))}
          </div>
        )}
        <textarea
          ref={area}
          rows={1}
          value={draft}
          aria-label="Message"
          placeholder={live.running ? "Write your next message…" : "Ask your model to do something. Type / for skills."}
          onChange={(e) => {
            setDraft(e.target.value);
            setDismissed(false);
            setHighlight(0);
          }}
          onKeyDown={(e) => {
            if (e.nativeEvent.isComposing) return;
            if (matches.length) {
              if (e.key === "ArrowDown" || e.key === "ArrowUp") {
                e.preventDefault();
                const step = e.key === "ArrowDown" ? 1 : -1;
                setHighlight((selected + step + matches.length) % matches.length);
                return;
              }
              if (e.key === "Tab" || (e.key === "Enter" && matches[selected].name !== typed)) {
                e.preventDefault();
                insertSkill(matches[selected].name);
                return;
              }
              if (e.key === "Escape") {
                setDismissed(true);
                return;
              }
            }
            if (e.key === "Enter" && !e.shiftKey) {
              e.preventDefault();
              send();
            } else if (e.key === "Escape" && live.running) {
              useChat.getState().stop(chat.id);
            }
          }}
          className="block max-h-56 w-full resize-none bg-transparent px-4 pt-3.5 pb-1.5 text-[14.5px] leading-relaxed outline-none placeholder:text-muted-foreground"
        />
        <div className="flex flex-wrap items-center gap-0.5 px-2 pb-2">
          <WorkspaceMenu chat={chat} />
          <ApprovalMenu chat={chat} />
          <ToolsMenu chat={chat} />
          <span className="flex-1" />
          <ModelPicker value={model} onPick={pickModel} />
          {live.running ? (
            <Button size="icon-sm" className="ml-1 rounded-full" aria-label="Stop (Esc)" title="Stop (Esc)" onClick={() => useChat.getState().stop(chat.id)}>
              <Square className="size-3 fill-current" />
            </Button>
          ) : (
            <Button size="icon-sm" className="ml-1 rounded-full" aria-label="Send" title="Send (Enter)" disabled={!draft.trim()} onClick={send}>
              <ArrowUp />
            </Button>
          )}
        </div>
      </div>
    </div>
  );
}
