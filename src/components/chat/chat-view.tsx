import { FolderTree, Globe, History } from "lucide-react";
import { IconButton, PageHeader } from "@/components/shared";
import { SidePanel } from "@/components/panel/side-panel";
import { Logo } from "@/components/logo";
import type { PanelTab } from "@/store/app";
import { useApp } from "@/store/app";
import { useChat } from "@/store/chat";
import { cn } from "@/lib/utils";
import { Composer } from "./composer";
import { Thread } from "./thread";
import { Welcome } from "./welcome";

const PANELS: { tab: PanelTab; label: string; icon: typeof Globe }[] = [
  { tab: "files", label: "Files", icon: FolderTree },
  { tab: "changes", label: "Changes", icon: History },
  { tab: "browser", label: "Browser", icon: Globe },
];

export function ChatView() {
  const chat = useChat((s) => (s.currentId ? s.conversations[s.currentId] : undefined));
  const panelOpen = useApp((s) => s.panelOpen);
  const panelTab = useApp((s) => s.panelTab);

  if (!chat) {
    return (
      <div className="grid flex-1 place-items-center">
        <Logo className="size-10 animate-pulse" />
      </div>
    );
  }
  const changes = chat.changes.filter((c) => !c.undone).length;

  return (
    <div className="relative flex min-w-0 flex-1">
      <section className="flex min-w-0 flex-1 flex-col">
        <PageHeader title={chat.messages.length ? chat.title : "New chat"}>
          {PANELS.map(({ tab, label, icon: Icon }) => {
            const active = panelOpen && panelTab === tab;
            return (
              <IconButton
                key={tab}
                label={label}
                aria-pressed={active}
                className={cn("relative", active && "bg-accent text-foreground")}
                onClick={() => useApp.setState(active ? { panelOpen: false } : { panelOpen: true, panelTab: tab })}
              >
                <Icon />
                {tab === "changes" && changes > 0 && (
                  <span className="absolute -top-0.5 -right-0.5 grid h-3.5 min-w-3.5 place-items-center rounded-full bg-brand px-0.5 text-[9px] font-semibold text-background">
                    {changes > 99 ? "99" : changes}
                  </span>
                )}
              </IconButton>
            );
          })}
        </PageHeader>
        {chat.messages.length ? <Thread key={chat.id} chat={chat} /> : <Welcome chatId={chat.id} />}
        <Composer chat={chat} />
      </section>
      {panelOpen && <SidePanel chat={chat} />}
    </div>
  );
}
