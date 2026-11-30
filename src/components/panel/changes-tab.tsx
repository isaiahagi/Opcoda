import { ArrowRightLeft, FilePen, FilePlus2, FolderPlus, History, Trash2, Undo2 } from "lucide-react";
import { Empty } from "@/components/shared";
import { Button } from "@/components/ui/button";
import { baseName, relativeTime } from "@/lib/format";
import type { Change, Conversation } from "@/lib/types";
import { cn } from "@/lib/utils";
import { idle, useChat } from "@/store/chat";

const KINDS = {
  create: { icon: FilePlus2, label: "Created" },
  modify: { icon: FilePen, label: "Edited" },
  delete: { icon: Trash2, label: "Deleted" },
  move: { icon: ArrowRightLeft, label: "Moved" },
  mkdir: { icon: FolderPlus, label: "New folder" },
};

function Row({ change, chatId, busy }: { change: Change; chatId: string; busy: boolean }) {
  const { icon: Icon, label } = KINDS[change.kind];
  // Edits and deletes need a saved copy to come back.
  const restorable = !["modify", "delete"].includes(change.kind) || Boolean(change.backup);
  return (
    <li className={cn("flex items-center gap-3 rounded-lg border bg-background/60 p-2.5", change.undone && "opacity-55")}>
      <Icon className={cn("size-4 shrink-0", change.kind === "delete" ? "text-destructive" : "text-muted-foreground")} />
      <div className="min-w-0 flex-1">
        <p className="selectable truncate text-[13px] font-medium" title={change.to ? `${change.path} → ${change.to}` : change.path}>
          {baseName(change.path)}
          {change.to && <span className="font-normal text-muted-foreground"> → {baseName(change.to)}</span>}
        </p>
        <p className="flex gap-2 text-[11px] text-muted-foreground">
          <span>{change.undone ? "Undone" : label}</span>
          {(change.added > 0 || change.removed > 0) && (
            <span className="font-mono">
              <span className="text-success">+{change.added}</span> <span className="text-destructive">−{change.removed}</span>
            </span>
          )}
          <span>{relativeTime(change.createdAt)}</span>
        </p>
      </div>
      {!change.undone &&
        (restorable ? (
          <Button variant="ghost" size="xs" disabled={busy} onClick={() => void useChat.getState().undo(chatId, change.id)}>
            <Undo2 /> Undo
          </Button>
        ) : (
          <span className="max-w-28 text-right text-[11px] text-muted-foreground">
            {change.kind === "delete" ? "In the Recycle Bin" : "Too large to undo"}
          </span>
        ))}
    </li>
  );
}

export function ChangesTab({ chat }: { chat: Conversation }) {
  const busy = useChat((s) => (s.live[chat.id] ?? idle).running);
  const changes = [...chat.changes].reverse();
  if (!changes.length) {
    return (
      <Empty icon={<History />} title="No changes yet">
        Every file the model creates, edits, moves or deletes is listed here so you can undo it. Changes made by terminal commands aren't
        tracked.
      </Empty>
    );
  }
  return (
    <div className="min-h-0 flex-1 overflow-y-auto p-2.5">
      <ul className="space-y-1.5">
        {changes.map((change) => (
          <Row key={change.id} change={change} chatId={chat.id} busy={busy} />
        ))}
      </ul>
    </div>
  );
}
