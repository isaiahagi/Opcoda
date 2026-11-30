import { X } from "lucide-react";
import { IconButton } from "@/components/shared";
import type { Conversation } from "@/lib/types";
import { cn } from "@/lib/utils";
import { type PanelTab, useApp } from "@/store/app";
import { BrowserTab } from "./browser-tab";
import { ChangesTab } from "./changes-tab";
import { FilesTab } from "./files-tab";

const TABS: { value: PanelTab; label: string }[] = [
  { value: "files", label: "Files" },
  { value: "changes", label: "Changes" },
  { value: "browser", label: "Browser" },
];

export function SidePanel({ chat }: { chat: Conversation }) {
  const tab = useApp((s) => s.panelTab);
  return (
    <aside
      aria-label="Workspace panel"
      className={cn(
        "animate-in slide-in-from-right-4 fade-in flex shrink-0 flex-col border-l bg-card duration-200",
        // Float over the chat on narrow windows instead of crushing it.
        "absolute inset-y-0 right-0 z-30 w-[min(420px,100%)] shadow-2xl xl:static xl:w-[440px] xl:shadow-none 2xl:w-[560px]",
      )}
    >
      <div className="flex h-13 shrink-0 items-center gap-1 border-b px-2.5">
        <div role="tablist" className="flex gap-0.5 rounded-lg bg-muted p-0.5">
          {TABS.map((t) => (
            <button
              type="button"
              role="tab"
              key={t.value}
              aria-selected={tab === t.value}
              onClick={() => useApp.setState({ panelTab: t.value })}
              className={cn(
                "rounded-md px-3 py-1 text-xs font-medium text-muted-foreground transition-colors",
                tab === t.value && "bg-background text-foreground shadow-sm",
              )}
            >
              {t.label}
            </button>
          ))}
        </div>
        <span className="flex-1" />
        <IconButton label="Close panel" onClick={() => useApp.setState({ panelOpen: false })}>
          <X />
        </IconButton>
      </div>
      {tab === "files" && <FilesTab key={`${chat.id}:${chat.workspace.folder}`} chat={chat} />}
      {tab === "changes" && <ChangesTab chat={chat} />}
      {tab === "browser" && <BrowserTab />}
    </aside>
  );
}
