import { ArrowDown, Brain, ChevronRight, CircleAlert, Info, RotateCcw } from "lucide-react";
import { memo, useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import { Logo } from "@/components/logo";
import { Button } from "@/components/ui/button";
import { shortModelName } from "@/lib/format";
import type { Conversation, Message } from "@/lib/types";
import { cn } from "@/lib/utils";
import { idle, type Live, useChat } from "@/store/chat";
import { CopyButton, Markdown } from "./markdown";
import { type CallState, ToolCard } from "./tool-card";

function Thinking({ text, streaming }: { text: string; streaming?: boolean }) {
  const [open, setOpen] = useState(false);
  return (
    <div>
      <button
        type="button"
        onClick={() => setOpen((o) => !o)}
        aria-expanded={open}
        className="flex items-center gap-1.5 text-[13px] text-muted-foreground transition-colors hover:text-foreground"
      >
        <Brain className="size-3.5" />
        <span className={cn(streaming && "shimmer-text")}>{streaming ? "Thinking" : "Thought process"}</span>
        <ChevronRight className={cn("size-3.5 transition-transform", open && "rotate-90")} />
      </button>
      {open && (
        <div className="selectable mt-2 max-h-72 overflow-y-auto border-l-2 pl-3 text-[13px] leading-relaxed whitespace-pre-wrap text-muted-foreground">
          {text}
        </div>
      )}
    </div>
  );
}

interface Turn {
  key: string;
  user?: Message;
  replies: Message[];
}

function toTurns(messages: Message[]): Turn[] {
  const turns: Turn[] = [];
  for (const message of messages) {
    if (message.role === "user") turns.push({ key: message.id, user: message, replies: [] });
    else {
      if (!turns.length) turns.push({ key: message.id, replies: [] });
      turns[turns.length - 1].replies.push(message);
    }
  }
  return turns;
}

function UserBubble({ message }: { message: Message }) {
  return (
    <div className="group flex items-end justify-end gap-1.5">
      <div className="opacity-0 transition-opacity group-focus-within:opacity-100 group-hover:opacity-100">
        <CopyButton text={() => message.content} label="Copy message" />
      </div>
      <div className="selectable max-w-[82%] rounded-2xl rounded-br-md bg-secondary px-4 py-2.5 text-[14.5px] leading-relaxed whitespace-pre-wrap [overflow-wrap:anywhere]">
        {message.content}
      </div>
    </div>
  );
}

interface AssistantProps {
  turn: Turn;
  live: Live;
  chatId: string;
  last: boolean;
}

const AssistantTurn = memo(function AssistantTurn({ turn, live, chatId, last }: AssistantProps) {
  const results = new Map(turn.replies.filter((m) => m.role === "tool").map((m) => [m.toolCallId, m]));
  const replies = turn.replies.filter((m) => m.role === "assistant");
  const streaming = last ? live.streaming : null;
  const running = last && live.running;
  if (!replies.length && !running) return null;

  const final = replies[replies.length - 1];
  const text = () => replies.map((m) => m.content).filter(Boolean).join("\n\n");
  const stateOf = (callId: string): CallState => {
    if (live.approvals.some((a) => a.callId === callId)) return "waiting";
    return running && live.activeCall === callId ? "running" : "queued";
  };
  const modelName = streaming?.model ?? final?.model;
  const speed = final?.stats?.tokensPerSecond;

  return (
    <div className="group flex gap-3.5">
      <Logo className="mt-0.5 size-6" />
      <div className="min-w-0 flex-1 space-y-3">
        {replies.map((message) => (
          <div key={message.id} className="space-y-3">
            {message.thinking && <Thinking text={message.thinking} />}
            {message.content && <Markdown text={message.content} />}
            {message.toolCalls?.length ? (
              <div className="space-y-1.5">
                {message.toolCalls.map((call) => (
                  <ToolCard key={call.id} call={call} result={results.get(call.id)} state={stateOf(call.id)} />
                ))}
              </div>
            ) : null}
            {message.status === "cancelled" && <p className="text-xs text-muted-foreground">You stopped this reply.</p>}
            {message.error && (
              <div
                className={cn(
                  "flex items-start gap-2.5 rounded-lg border p-3 text-[13px]",
                  message.status === "error" ? "border-destructive/35 bg-destructive/8" : "bg-muted/50",
                )}
              >
                {message.status === "error" ? (
                  <CircleAlert className="mt-0.5 size-4 shrink-0 text-destructive" />
                ) : (
                  <Info className="mt-0.5 size-4 shrink-0 text-muted-foreground" />
                )}
                <p className="selectable min-w-0 flex-1 leading-relaxed [overflow-wrap:anywhere]">{message.error}</p>
              </div>
            )}
          </div>
        ))}
        {streaming && (
          <div className="space-y-3">
            {streaming.thinking && <Thinking text={streaming.thinking} streaming={!streaming.content} />}
            {streaming.content && (
              <div className="caret-blink-host">
                <Markdown text={streaming.content} />
              </div>
            )}
          </div>
        )}
        {running && !live.approvals.length && (!streaming || (!streaming.content && !streaming.thinking)) && !live.activeCall && (
          <p className="shimmer-text text-[13px]">{streaming ? "Waiting for the model" : "Working"}</p>
        )}
        {running && streaming?.content && <span className="caret-blink block h-4" />}
        {!running && final && (
          <div className="flex h-6 items-center gap-1 text-[11px] text-muted-foreground">
            {text() && <CopyButton text={text} label="Copy reply" />}
            {last && (
              <Button variant="ghost" size="xs" className="text-muted-foreground" onClick={() => void useChat.getState().retry(chatId)}>
                <RotateCcw /> Retry
              </Button>
            )}
            <span className="ml-1 truncate opacity-0 transition-opacity group-hover:opacity-100">
              {modelName ? shortModelName(modelName) : ""}
              {speed ? ` · ${speed.toFixed(1)} tokens/s` : ""}
            </span>
          </div>
        )}
      </div>
    </div>
  );
});

export function Thread({ chat }: { chat: Conversation }) {
  const live = useChat((s) => s.live[chat.id]) ?? idle;
  const turns = useMemo(() => toTurns(chat.messages), [chat.messages]);
  const scroller = useRef<HTMLDivElement>(null);
  const content = useRef<HTMLDivElement>(null);
  const stuck = useRef(true);
  const [away, setAway] = useState(false);

  const toBottom = () => {
    const el = scroller.current;
    if (el) el.scrollTop = el.scrollHeight;
  };

  // Start each chat, and each new question, at the bottom.
  useLayoutEffect(() => {
    stuck.current = true;
    toBottom();
  }, [chat.id, turns.length]);

  // Follow new text unless the user has scrolled up to read.
  useEffect(() => {
    const observer = new ResizeObserver(() => stuck.current && toBottom());
    if (content.current) observer.observe(content.current);
    if (scroller.current) observer.observe(scroller.current);
    return () => observer.disconnect();
  }, []);

  return (
    <div className="relative min-h-0 flex-1">
      <div
        ref={scroller}
        onScroll={(e) => {
          const el = e.currentTarget;
          const distance = el.scrollHeight - el.scrollTop - el.clientHeight;
          stuck.current = distance < 60;
          setAway(distance > 240);
        }}
        className="h-full overflow-y-auto"
      >
        <div ref={content} className="mx-auto w-full max-w-3xl space-y-7 px-6 pt-8 pb-6">
          {turns.map((turn, i) => (
            <div key={turn.key} className="space-y-7">
              {turn.user && <UserBubble message={turn.user} />}
              {/* Finished turns get the shared idle state so they never re-render while streaming. */}
              <AssistantTurn turn={turn} chatId={chat.id} last={i === turns.length - 1} live={i === turns.length - 1 ? live : idle} />
              {i === turns.length - 1 && !live.running && turn.user && !turn.replies.length && (
                <div className="flex justify-end">
                  <Button variant="outline" size="sm" onClick={() => void useChat.getState().retry(chat.id)}>
                    <RotateCcw /> Get a reply
                  </Button>
                </div>
              )}
            </div>
          ))}
          {live.notice && (
            <p className="flex items-start gap-2 rounded-lg border bg-muted/50 p-3 text-[13px] text-muted-foreground">
              <Info className="mt-0.5 size-4 shrink-0" /> {live.notice}
            </p>
          )}
        </div>
      </div>
      {away && (
        <Button
          variant="outline"
          size="icon-sm"
          aria-label="Jump to latest"
          className="absolute bottom-3 left-1/2 -translate-x-1/2 rounded-full bg-popover shadow-md"
          onClick={() => {
            stuck.current = true;
            toBottom();
          }}
        >
          <ArrowDown />
        </Button>
      )}
    </div>
  );
}
