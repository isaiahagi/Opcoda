import { ArrowLeft, ChevronRight, ExternalLink, File, Folder, Link2, RefreshCw } from "lucide-react";
import { useCallback, useEffect, useState } from "react";
import { CopyButton } from "@/components/chat/markdown";
import { Empty, IconButton } from "@/components/shared";
import { api, attempt, errorText } from "@/lib/api";
import { baseName, formatBytes } from "@/lib/format";
import type { Conversation, FileEntry, FilePreview } from "@/lib/types";
import { cn } from "@/lib/utils";
import { idle, useChat } from "@/store/chat";

interface TreeProps {
  chatId: string;
  path: string;
  depth: number;
  version: number;
  onOpen: (path: string) => void;
}

function Tree({ chatId, path, depth, version, onOpen }: TreeProps) {
  const [entries, setEntries] = useState<FileEntry[] | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [open, setOpen] = useState<Set<string>>(new Set());

  useEffect(() => {
    let current = true;
    api.listFiles(chatId, path).then(
      (list) => current && (setEntries(list), setError(null)),
      (e) => current && setError(errorText(e)),
    );
    return () => {
      current = false;
    };
  }, [chatId, path, version]);

  if (error) return <p className="selectable px-3 py-2 text-xs text-destructive">{error}</p>;
  if (!entries) return null;
  if (!entries.length && depth === 0) {
    return (
      <Empty icon={<Folder />} title="This folder is empty">
        Files the model creates will appear here.
      </Empty>
    );
  }

  return (
    <ul>
      {entries.slice(0, 300).map((entry) => {
        const expanded = open.has(entry.path);
        return (
          <li key={entry.path}>
            <button
              type="button"
              aria-expanded={entry.isDir ? expanded : undefined}
              disabled={entry.isLink}
              onClick={() => {
                if (!entry.isDir) return onOpen(entry.path);
                setOpen((s) => {
                  const next = new Set(s);
                  if (!next.delete(entry.path)) next.add(entry.path);
                  return next;
                });
              }}
              style={{ paddingLeft: 10 + depth * 14 }}
              className="flex h-7 w-full items-center gap-1.5 rounded-md pr-2.5 text-left text-[13px] hover:bg-accent disabled:opacity-50"
            >
              <ChevronRight
                className={cn("size-3.5 shrink-0 text-muted-foreground transition-transform", expanded && "rotate-90", !entry.isDir && "invisible")}
              />
              {entry.isLink ? (
                <Link2 className="size-3.5 shrink-0 text-muted-foreground" />
              ) : entry.isDir ? (
                <Folder className="size-3.5 shrink-0 text-brand" />
              ) : (
                <File className="size-3.5 shrink-0 text-muted-foreground" />
              )}
              <span className="truncate">{entry.name}</span>
              {!entry.isDir && <span className="ml-auto shrink-0 text-[11px] text-muted-foreground">{formatBytes(entry.size)}</span>}
            </button>
            {expanded && <Tree chatId={chatId} path={entry.path} depth={depth + 1} version={version} onOpen={onOpen} />}
          </li>
        );
      })}
      {entries.length > 300 && <li className="px-3 py-1 text-xs text-muted-foreground">{entries.length - 300} more not shown</li>}
    </ul>
  );
}

export function FilesTab({ chat }: { chat: Conversation }) {
  const [version, setVersion] = useState(0);
  const [preview, setPreview] = useState<FilePreview | null>(null);
  const running = useChat((s) => (s.live[chat.id] ?? idle).running);

  const open = useCallback(
    async (path: string) => {
      const file = await attempt(api.previewFile(chat.id, path));
      if (file) setPreview(file);
    },
    [chat.id],
  );

  // Refresh after the model changes something or finishes (commands can change files too).
  useEffect(() => setVersion((v) => v + 1), [chat.changes, running]);
  useEffect(() => {
    if (preview) api.previewFile(chat.id, preview.path).then(setPreview, () => setPreview(null));
    // Only re-read when the tree refreshes.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [version]);

  if (preview) {
    return (
      <div className="flex min-h-0 flex-1 flex-col">
        <div className="flex h-10 shrink-0 items-center gap-1.5 border-b px-2">
          <IconButton label="Back to files" onClick={() => setPreview(null)}>
            <ArrowLeft />
          </IconButton>
          <span className="min-w-0 flex-1 truncate font-mono text-xs" title={preview.path}>
            {baseName(preview.path)}
          </span>
          <span className="text-[11px] text-muted-foreground">{formatBytes(preview.size)}</span>
          {!preview.binary && <CopyButton text={() => preview.content} label="Copy file" />}
        </div>
        {preview.binary ? (
          <Empty icon={<File />} title="No preview">
            This isn't a text file, or it's too large to show.
          </Empty>
        ) : (
          <pre className="selectable min-h-0 flex-1 overflow-auto p-3 font-mono text-[12px] leading-relaxed">
            {preview.content}
            {preview.truncated && "\n\n[preview cut off]"}
          </pre>
        )}
      </div>
    );
  }

  return (
    <div className="flex min-h-0 flex-1 flex-col">
      <div className="flex h-10 shrink-0 items-center gap-1 border-b px-3">
        <span className="min-w-0 flex-1 truncate text-xs text-muted-foreground" title={chat.workspace.folder}>
          {chat.workspace.folder}
        </span>
        <IconButton label="Refresh" onClick={() => setVersion((v) => v + 1)}>
          <RefreshCw />
        </IconButton>
        <IconButton label="Show in Explorer" onClick={() => void attempt(api.openFolder(chat.id))}>
          <ExternalLink />
        </IconButton>
      </div>
      <div className="min-h-0 flex-1 overflow-auto p-1.5">
        <Tree chatId={chat.id} path="." depth={0} version={version} onOpen={(p) => void open(p)} />
      </div>
    </div>
  );
}
