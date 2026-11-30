import { ArrowDownToLine, Boxes, MoreHorizontal, Pencil, Search, Settings, Sparkles, SquarePen, Trash2 } from "lucide-react";
import { useMemo, useState } from "react";
import { Logo } from "@/components/logo";
import { Confirm, type ConfirmRequest } from "@/components/shared";
import { UserAvatar } from "@/components/user-avatar";
import { Button } from "@/components/ui/button";
import { DropdownMenu, DropdownMenuContent, DropdownMenuItem, DropdownMenuTrigger } from "@/components/ui/dropdown-menu";
import { dayGroup, formatBytes } from "@/lib/format";
import type { Summary } from "@/lib/types";
import { cn } from "@/lib/utils";
import { useApp } from "@/store/app";
import { useChat } from "@/store/chat";

function NavItem({ icon, label, active, onClick }: { icon: React.ReactNode; label: string; active?: boolean; onClick: () => void }) {
  return (
    <button
      type="button"
      onClick={onClick}
      aria-current={active ? "page" : undefined}
      className={cn(
        "flex h-8 w-full items-center gap-2.5 rounded-md px-2.5 text-[13px] text-foreground/80 transition-colors hover:bg-accent hover:text-foreground [&_svg]:size-4",
        active && "bg-accent font-medium text-foreground",
      )}
    >
      {icon}
      {label}
    </button>
  );
}

function ChatRow({ chat, onDelete }: { chat: Summary; onDelete: () => void }) {
  const active = useChat((s) => s.currentId === chat.id);
  const live = useChat((s) => s.live[chat.id]);
  const view = useApp((s) => s.view);
  const [renaming, setRenaming] = useState<string | null>(null);

  const finish = (save: boolean) => {
    if (save && renaming?.trim() && renaming.trim() !== chat.title) void useChat.getState().rename(chat.id, renaming);
    setRenaming(null);
  };

  if (renaming !== null) {
    return (
      <input
        autoFocus
        value={renaming}
        aria-label="Chat name"
        onChange={(e) => setRenaming(e.target.value)}
        onFocus={(e) => e.target.select()}
        onBlur={() => finish(true)}
        onKeyDown={(e) => {
          if (e.key === "Enter") finish(true);
          if (e.key === "Escape") finish(false);
        }}
        className="h-8 w-full rounded-md border bg-background px-2.5 text-[13px] outline-none focus:ring-2 focus:ring-ring/50"
      />
    );
  }

  return (
    <div
      className={cn(
        "group relative flex h-8 items-center rounded-md text-[13px] text-foreground/75 transition-colors hover:bg-accent hover:text-foreground",
        active && view === "chat" && "bg-accent text-foreground",
      )}
    >
      <button type="button" className="flex h-full min-w-0 flex-1 items-center gap-2 px-2.5 text-left" onClick={() => void useChat.getState().open(chat.id)}>
        {live?.running && (
          <span
            className={cn("size-1.5 shrink-0 rounded-full", live.approvals.length ? "bg-warning" : "animate-pulse bg-brand")}
            title={live.approvals.length ? "Waiting for your approval" : "Working"}
          />
        )}
        <span className="truncate">{chat.title}</span>
      </button>
      <DropdownMenu>
        <DropdownMenuTrigger
          aria-label={`Options for ${chat.title}`}
          className="mr-1 grid size-6 shrink-0 place-items-center rounded text-muted-foreground opacity-0 group-hover:opacity-100 hover:text-foreground focus-visible:opacity-100 data-[state=open]:opacity-100"
        >
          <MoreHorizontal className="size-4" />
        </DropdownMenuTrigger>
        <DropdownMenuContent align="start" onCloseAutoFocus={(e) => e.preventDefault()}>
          <DropdownMenuItem onSelect={() => setTimeout(() => setRenaming(chat.title), 0)}>
            <Pencil /> Rename
          </DropdownMenuItem>
          <DropdownMenuItem variant="destructive" onSelect={onDelete}>
            <Trash2 /> Delete
          </DropdownMenuItem>
        </DropdownMenuContent>
      </DropdownMenu>
    </div>
  );
}

function DownloadStrip() {
  const downloads = useApp((s) => s.downloads);
  const active = downloads.filter((d) => d.status === "downloading");
  if (!active.length) return null;
  const done = active.reduce((n, d) => n + d.completed, 0);
  const total = active.reduce((n, d) => n + d.total, 0);
  const percent = total ? Math.min(100, (done / total) * 100) : 0;
  return (
    <button
      type="button"
      onClick={() => useApp.getState().showModels()}
      className="mb-1 w-full rounded-lg border bg-card/60 p-2.5 text-left transition-colors hover:bg-accent"
    >
      <span className="flex items-center gap-2 text-xs font-medium">
        <ArrowDownToLine className="size-3.5 text-brand" />
        {active.length === 1 ? "Downloading model" : `${active.length} downloads`}
        <span className="ml-auto tabular-nums text-muted-foreground">{total ? `${Math.floor(percent)}%` : formatBytes(done)}</span>
      </span>
      <span className="mt-2 block h-1 overflow-hidden rounded-full bg-muted">
        <span className="block h-full rounded-full bg-brand transition-[width] duration-300" style={{ width: `${percent}%` }} />
      </span>
    </button>
  );
}

export function AppSidebar() {
  const open = useApp((s) => s.sidebarOpen);
  const view = useApp((s) => s.view);
  const settingsTab = useApp((s) => s.settingsTab);
  const profile = useApp((s) => s.settings.profile);
  const providers = useApp((s) => s.providers);
  const summaries = useChat((s) => s.summaries);
  const currentId = useChat((s) => s.currentId);
  const [query, setQuery] = useState("");
  const [confirm, setConfirm] = useState<ConfirmRequest | null>(null);

  const groups = useMemo(() => {
    const wanted = query.trim().toLowerCase();
    // Untouched chats stay out of the list unless one is open.
    const visible = summaries.filter(
      (s) => (s.messageCount > 0 || s.id === currentId) && s.title.toLowerCase().includes(wanted),
    );
    const map = new Map<string, Summary[]>();
    for (const chat of visible) {
      const key = dayGroup(chat.updatedAt);
      map.set(key, [...(map.get(key) ?? []), chat]);
    }
    return [...map];
  }, [summaries, currentId, query]);

  const connected = providers.filter((p) => p.status.state === "running").length;

  return (
    <aside
      inert={!open}
      className={cn("flex h-full w-64 shrink-0 flex-col transition-[margin] duration-200 ease-out", !open && "-ml-64")}
    >
      <div className="flex h-14 items-center gap-2.5 px-4">
        <Logo className="size-7" />
        <span className="text-[15px] font-semibold tracking-tight">Opcoda</span>
      </div>

      <div className="space-y-0.5 px-2.5">
        <Button className="mb-2 w-full justify-start" size="sm" onClick={() => void useChat.getState().newChat()}>
          <SquarePen /> New chat
          <kbd className="ml-auto font-sans text-[11px] font-normal opacity-60">Ctrl N</kbd>
        </Button>
        <NavItem icon={<Boxes />} label="Models" active={view === "models"} onClick={() => useApp.getState().showModels()} />
        <NavItem
          icon={<Sparkles />}
          label="Skills"
          active={view === "settings" && settingsTab === "skills"}
          onClick={() => useApp.getState().showSettings("skills")}
        />
        <NavItem
          icon={<Settings />}
          label="Settings"
          active={view === "settings" && settingsTab !== "skills"}
          onClick={() => useApp.getState().showSettings(settingsTab === "skills" ? "profile" : settingsTab)}
        />
      </div>

      <div className="mt-4 flex min-h-0 flex-1 flex-col">
        {summaries.filter((s) => s.messageCount > 0).length > 6 && (
          <label className="mx-2.5 mb-2 flex h-8 items-center gap-2 rounded-md border bg-card/40 px-2.5 text-muted-foreground focus-within:ring-2 focus-within:ring-ring/50">
            <Search className="size-3.5" />
            <input
              value={query}
              onChange={(e) => setQuery(e.target.value)}
              placeholder="Search chats"
              aria-label="Search chats"
              className="min-w-0 flex-1 bg-transparent text-[13px] text-foreground outline-none placeholder:text-muted-foreground"
            />
          </label>
        )}
        <nav aria-label="Chats" className="min-h-0 flex-1 overflow-y-auto px-2.5 pb-2">
          {groups.map(([label, chats]) => (
            <section key={label} className="mb-3">
              <h2 className="px-2.5 pb-1 text-[11px] font-medium text-muted-foreground">{label}</h2>
              <div className="space-y-px">
                {chats.map((chat) => (
                  <ChatRow
                    key={chat.id}
                    chat={chat}
                    onDelete={() =>
                      setConfirm({
                        title: "Delete this chat?",
                        description: `"${chat.title}" and its undo history will be permanently deleted. Files the model made are kept.`,
                        action: "Delete chat",
                        destructive: true,
                        onConfirm: () => void useChat.getState().remove(chat.id),
                      })
                    }
                  />
                ))}
              </div>
            </section>
          ))}
        </nav>
      </div>

      <div className="p-2.5">
        <DownloadStrip />
        <button
          type="button"
          onClick={() => useApp.getState().showSettings("profile")}
          className="flex w-full items-center gap-2.5 rounded-lg p-2 text-left transition-colors hover:bg-accent"
        >
          <UserAvatar className="size-8" />
          <span className="min-w-0 flex-1">
            <span className="block truncate text-[13px] font-medium">{profile.name || "Your profile"}</span>
            <span className="flex items-center gap-1.5 text-[11px] text-muted-foreground">
              <span className={cn("size-1.5 rounded-full", connected ? "bg-success" : "bg-muted-foreground/50")} />
              {connected ? `${connected} model ${connected === 1 ? "server" : "servers"} running` : "No model server running"}
            </span>
          </span>
        </button>
      </div>
      <Confirm request={confirm} onClose={() => setConfirm(null)} />
    </aside>
  );
}
