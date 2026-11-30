import { FilePen, Globe, MousePointerClick, ShieldQuestion, SquareTerminal, Trash2 } from "lucide-react";
import { useState } from "react";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import type { ApprovalRequest } from "@/lib/types";
import { cn } from "@/lib/utils";
import { useChat } from "@/store/chat";

const ICONS = {
  read: ShieldQuestion,
  write: FilePen,
  delete: Trash2,
  command: SquareTerminal,
  website: Globe,
  interact: MousePointerClick,
  safe: ShieldQuestion,
};

function Preview({ request }: { request: ApprovalRequest }) {
  return (
    <pre className="selectable max-h-52 overflow-auto rounded-md border bg-background p-2.5 font-mono text-[11.5px] leading-relaxed">
      {request.diff ? (
        request.preview!.split("\n").map((line, i) => (
          <div
            key={i}
            className={cn(
              "min-h-[1.5em] whitespace-pre-wrap",
              line.startsWith("+ ") && "bg-success/12 text-success",
              line.startsWith("- ") && "bg-destructive/12 text-destructive",
            )}
          >
            {line}
          </div>
        ))
      ) : (
        <span className="whitespace-pre-wrap">{request.preview}</span>
      )}
    </pre>
  );
}

export function ApprovalCard({ request, waiting }: { request: ApprovalRequest; waiting: number }) {
  const [explaining, setExplaining] = useState(false);
  const [note, setNote] = useState("");
  const decide = useChat((s) => s.decide);
  const Icon = ICONS[request.risk] ?? ShieldQuestion;
  const dangerous = request.risk === "delete" || request.risk === "command";

  return (
    <div
      role="alertdialog"
      aria-label={`Approval needed: ${request.title}`}
      className="animate-in fade-in slide-in-from-bottom-2 overflow-hidden rounded-xl border border-warning/45 bg-popover shadow-lg duration-200"
    >
      <div className="flex items-start gap-3 p-3.5">
        <span
          className={cn(
            "grid size-8 shrink-0 place-items-center rounded-lg",
            dangerous ? "bg-destructive/12 text-destructive" : "bg-warning/14 text-warning",
          )}
        >
          <Icon className="size-4" />
        </span>
        <div className="min-w-0 flex-1">
          <p className="truncate text-sm font-medium">{request.title}</p>
          <p className="selectable truncate text-xs text-muted-foreground" title={request.detail}>
            {request.detail || "The model wants to do this."}
          </p>
        </div>
        <span className="shrink-0 text-[11px] font-medium text-warning">
          Needs your OK{waiting > 1 ? ` · ${waiting} waiting` : ""}
        </span>
      </div>
      {request.preview && (
        <div className="px-3.5 pb-3">
          <Preview request={request} />
          {request.risk === "command" && (
            <p className="mt-2 text-xs text-muted-foreground">
              Commands run with your Windows permissions and are not limited to the working folder.
            </p>
          )}
        </div>
      )}
      <div className="flex flex-wrap items-center gap-2 border-t bg-muted/30 px-3.5 py-2.5">
        {explaining ? (
          <form
            className="flex min-w-0 flex-1 gap-2"
            onSubmit={(e) => {
              e.preventDefault();
              void decide(request, { choice: "deny", note });
            }}
          >
            <Input
              autoFocus
              value={note}
              onChange={(e) => setNote(e.target.value)}
              onKeyDown={(e) => e.key === "Escape" && setExplaining(false)}
              placeholder="What should it do instead?"
              className="h-8 text-[13px]"
            />
            <Button type="submit" size="sm" variant="outline">
              Deny
            </Button>
          </form>
        ) : (
          <>
            <Button size="sm" variant="outline" onClick={() => void decide(request, { choice: "deny", note: "" })}>
              Deny
            </Button>
            <Button size="sm" variant="ghost" className="text-muted-foreground" onClick={() => setExplaining(true)}>
              Say why
            </Button>
            <span className="flex-1" />
            {request.rememberLabel && (
              <Button size="sm" variant="ghost" onClick={() => void decide(request, { choice: "chat" })}>
                {request.rememberLabel}
              </Button>
            )}
            <Button size="sm" onClick={() => void decide(request, { choice: "once" })}>
              Allow once
            </Button>
          </>
        )}
      </div>
    </div>
  );
}
