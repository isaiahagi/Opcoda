import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { useEffect, useState } from "react";
import { toast } from "sonner";
import { ChatView } from "@/components/chat/chat-view";
import { AppSidebar } from "@/components/layout/app-sidebar";
import { Logo } from "@/components/logo";
import { Onboarding } from "@/components/onboarding";
import { Button } from "@/components/ui/button";
import { Toaster } from "@/components/ui/sonner";
import { TooltipProvider } from "@/components/ui/tooltip";
import { api, errorText } from "@/lib/api";
import { syncWindowTheme } from "@/lib/theme";
import type { AppEvent } from "@/lib/types";
import { ModelsPage } from "@/pages/models";
import { SettingsPage } from "@/pages/settings";
import { useApp } from "@/store/app";
import { useChat } from "@/store/chat";

/** Subscribe to backend events, then load everything. Runs once per window. */
let started: Promise<void> | null = null;

function startup(): Promise<void> {
  started ??= (async () => {
    await listen<AppEvent>("app-event", (e) => useChat.getState().handle(e.payload));
    const boot = await api.bootstrap();
    useApp.getState().load(boot);
    syncWindowTheme(boot.settings.theme);
    if (boot.warning) toast.warning(boot.warning, { duration: 15000 });
    await useChat.getState().restore(boot.conversations, boot.running, boot.approvals);
    void useApp.getState().scan();
  })().catch((error) => {
    started = null;
    throw error;
  });
  return started;
}

function useShortcuts() {
  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      if (!(event.ctrlKey || event.metaKey) || event.altKey) return;
      const key = event.key.toLowerCase();
      if (key === "n") void useChat.getState().newChat();
      else if (key === "b") useApp.setState((s) => ({ sidebarOpen: !s.sidebarOpen }));
      else if (key === ",") useApp.getState().showSettings();
      else return;
      event.preventDefault();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, []);
}

export default function App() {
  const ready = useApp((s) => s.ready);
  const view = useApp((s) => s.view);
  const onboarded = useApp((s) => s.settings?.onboarded);
  const [failure, setFailure] = useState<string | null>(null);
  useShortcuts();

  const load = () => {
    setFailure(null);
    startup().catch((error) => setFailure(errorText(error)));
  };
  useEffect(load, []);

  // The window starts hidden; show it once there is something to look at.
  useEffect(() => {
    if (!ready && !failure) return;
    requestAnimationFrame(() => void getCurrentWindow().show().catch(() => {}));
  }, [ready, failure]);

  // Model apps are often started after Opcoda, so look again when the window regains focus.
  useEffect(() => {
    let last = Date.now();
    const onFocus = () => {
      if (useApp.getState().ready && Date.now() - last > 5000) {
        last = Date.now();
        void useApp.getState().scan();
      }
    };
    window.addEventListener("focus", onFocus);
    return () => window.removeEventListener("focus", onFocus);
  }, []);

  if (!ready) {
    return (
      <div className="flex h-full flex-col items-center justify-center gap-4 bg-background">
        <Logo className={failure ? "size-12" : "size-12 animate-pulse"} />
        {failure && (
          <>
            <p className="selectable max-w-md text-center text-sm text-muted-foreground">{failure}</p>
            <Button size="sm" onClick={load}>
              Try again
            </Button>
          </>
        )}
      </div>
    );
  }

  return (
    <TooltipProvider delayDuration={300}>
      <div className="flex h-full bg-sidebar">
        <AppSidebar />
        <main className="app-inset flex min-w-0 flex-1 overflow-hidden border-border bg-background">
          {view === "chat" && <ChatView />}
          {view === "models" && <ModelsPage />}
          {view === "settings" && <SettingsPage />}
        </main>
      </div>
      {!onboarded && <Onboarding />}
      <Toaster position="bottom-right" />
    </TooltipProvider>
  );
}
