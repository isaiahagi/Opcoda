import {
  ArrowLeft,
  ArrowRightLeft,
  Ban,
  Check,
  ChevronRight,
  CircleAlert,
  FilePen,
  FilePlus2,
  FileText,
  FolderOpen,
  FolderPlus,
  FolderSearch,
  Globe,
  LoaderCircle,
  MousePointerClick,
  Search,
  ShieldQuestion,
  Sparkles,
  Square,
  SquareTerminal,
  TextCursorInput,
  Trash2,
  Wrench,
} from "lucide-react";
import { type ComponentType, memo, useState } from "react";
import type { Message, ToolCall } from "@/lib/types";
import { cn } from "@/lib/utils";
import { useApp } from "@/store/app";

type Args = Record<string, unknown>;

function argsOf(call: ToolCall): Args {
  return call.arguments && typeof call.arguments === "object" ? (call.arguments as Args) : {};
}

function pick(args: Args, ...names: string[]): string {
  for (const name of names) {
    const value = args[name];
    if (typeof value === "string" || typeof value === "number") return String(value);
  }
  return "";
}

interface Description {
  icon: ComponentType<{ className?: string }>;
  verb: string;
  target: string;
}

export function describeCall(call: ToolCall): Description {
  const a = argsOf(call);
  const path = pick(a, "path", "file_path", "filename", "file");
  switch (call.name) {
    case "list_directory":
      return { icon: FolderOpen, verb: "List", target: path || "the folder" };
    case "read_file":
      return { icon: FileText, verb: "Read", target: path };
    case "search_files":
      return { icon: FolderSearch, verb: "Search files for", target: pick(a, "query", "pattern", "text") };
    case "write_file":
      return { icon: FilePlus2, verb: "Write", target: path };
    case "edit_file":
      return { icon: FilePen, verb: "Edit", target: path };
    case "create_folder":
      return { icon: FolderPlus, verb: "New folder", target: path };
    case "move_path":
      return { icon: ArrowRightLeft, verb: "Move", target: `${pick(a, "from", "source")} → ${pick(a, "to", "destination")}` };
    case "delete_path":
      return { icon: Trash2, verb: "Delete", target: path };
    case "run_command":
      return { icon: SquareTerminal, verb: "Run", target: pick(a, "command", "cmd") };
    case "browser_search":
      return { icon: Search, verb: "Search the web for", target: pick(a, "query", "q") };
    case "browser_navigate":
      return { icon: Globe, verb: "Open", target: pick(a, "url", "address", "path") };
    case "browser_read":
      return { icon: Globe, verb: "Read the page", target: "" };
    case "browser_click":
      return { icon: MousePointerClick, verb: "Click element", target: pick(a, "element", "id") };
    case "browser_type":
      return { icon: TextCursorInput, verb: "Type", target: pick(a, "text", "value") };
    case "browser_scroll":
      return { icon: Globe, verb: "Scroll", target: pick(a, "direction") };
    case "browser_back":
      return { icon: ArrowLeft, verb: "Go back", target: "" };
    case "use_skill":
      return { icon: Sparkles, verb: "Use skill", target: pick(a, "name", "skill") };
    default:
      return { icon: Wrench, verb: call.name, target: "" };
  }
}

function Block({ label, text }: { label: string; text: string }) {
  return (
    <div>
      <p className="mb-1 text-[11px] font-medium text-muted-foreground">{label}</p>
      <pre className="selectable max-h-56 overflow-auto rounded-md border bg-background p-2.5 font-mono text-[11.5px] leading-relaxed whitespace-pre-wrap">
        {text}
      </pre>
    </div>
  );
}

function inputText(call: ToolCall): string | null {
  const a = argsOf(call);
  if (call.name === "write_file") return pick(a, "content", "text", "contents");
  if (call.name === "run_command") return pick(a, "command", "cmd");
  if (call.name === "edit_file") {
    return `--- replace\n${pick(a, "old_text", "old_string", "old")}\n+++ with\n${pick(a, "new_text", "new_string", "new")}`;
  }
  const keys = Object.keys(a);
  if (keys.length === 0 || (keys.length === 1 && ["path", "url", "query", "name"].includes(keys[0]))) return null;
  return JSON.stringify(call.arguments, null, 2);
}

export type CallState = "running" | "waiting" | "queued";

export const ToolCard = memo(function ToolCard({ call, result, state }: { call: ToolCall; result?: Message; state: CallState }) {
  const [open, setOpen] = useState(false);
  const { icon: Icon, verb, target } = describeCall(call);
  const status = result?.status;
  const input = open ? inputText(call) : null;

  return (
    <div className={cn("overflow-hidden rounded-lg border bg-card/60 transition-colors", state === "waiting" && !result && "border-warning/50")}>
      <button
        type="button"
        onClick={() => setOpen((o) => !o)}
        aria-expanded={open}
        className="flex h-9 w-full items-center gap-2.5 px-3 text-left text-[13px] transition-colors hover:bg-accent/60"
      >
        <Icon className="size-3.5 shrink-0 text-muted-foreground" />
        <span className="shrink-0 font-medium">{verb}</span>
        <span className="min-w-0 flex-1 truncate font-mono text-[12px] text-muted-foreground">{target}</span>
        {result ? (
          status === "ok" ? (
            <Check className="size-3.5 shrink-0 text-success" aria-label="Done" />
          ) : status === "denied" ? (
            <span className="flex shrink-0 items-center gap-1 text-xs text-muted-foreground">
              <Ban className="size-3.5" /> Declined
            </span>
          ) : status === "cancelled" ? (
            <Square className="size-3 shrink-0 text-muted-foreground" aria-label="Stopped" />
          ) : (
            <span className="flex shrink-0 items-center gap-1 text-xs text-destructive">
              <CircleAlert className="size-3.5" /> Failed
            </span>
          )
        ) : state === "waiting" ? (
          <ShieldQuestion className="size-3.5 shrink-0 text-warning" aria-label="Waiting for approval" />
        ) : state === "running" ? (
          <LoaderCircle className="size-3.5 shrink-0 animate-spin text-brand" aria-label="Running" />
        ) : (
          <span className="size-1.5 shrink-0 rounded-full bg-muted-foreground/40" />
        )}
        <ChevronRight className={cn("size-3.5 shrink-0 text-muted-foreground transition-transform", open && "rotate-90")} />
      </button>
      {open && (
        <div className="space-y-2.5 border-t p-3">
          {input !== null && <Block label="Input" text={input} />}
          {result ? <Block label="Result" text={result.content} /> : <p className="text-xs text-muted-foreground">No result yet.</p>}
          {call.name.startsWith("browser_") && (
            <button type="button" className="text-xs font-medium text-brand hover:underline" onClick={() => useApp.getState().showPanel("browser")}>
              Show the browser
            </button>
          )}
        </div>
      )}
    </div>
  );
});
