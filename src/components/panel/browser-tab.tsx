import { ArrowLeft, Globe, Power, RotateCw } from "lucide-react";
import { useCallback, useEffect, useRef, useState } from "react";
import { Empty, IconButton } from "@/components/shared";
import { api, attempt } from "@/lib/api";
import type { BrowserInput, BrowserView } from "@/lib/types";
import { useApp } from "@/store/app";
import { useChat } from "@/store/chat";

const SPECIAL_KEYS = new Set(["Enter", "Backspace", "Tab", "Escape", "Delete", "ArrowUp", "ArrowDown", "ArrowLeft", "ArrowRight"]);

export function BrowserTab() {
  const [view, setView] = useState<BrowserView | null>(null);
  const [address, setAddress] = useState("");
  const [busy, setBusy] = useState(false);
  const tick = useApp((s) => s.browserTick);
  const headless = useApp((s) => s.settings.browser.headless);
  const working = useChat((s) => Object.values(s.live).some((l) => l.running));
  const editing = useRef(false);
  const loading = useRef(false);
  const again = useRef(false);

  const refresh = useCallback(async () => {
    // One screenshot at a time; remember if another was asked for meanwhile.
    if (loading.current) {
      again.current = true;
      return;
    }
    loading.current = true;
    do {
      again.current = false;
      const next = await api.browserView().catch(() => undefined);
      if (next !== undefined) {
        setView(next);
        if (!editing.current) setAddress(next && next.url !== "about:blank" ? next.url : "");
      }
    } while (again.current);
    loading.current = false;
  }, []);

  useEffect(() => {
    void refresh();
  }, [refresh, tick]);

  // Follow along while a model is working, and keep an idle page reasonably fresh.
  const open = view !== null;
  useEffect(() => {
    if (!open && !working) return;
    const timer = window.setInterval(() => document.hasFocus() && void refresh(), working ? 2000 : 5000);
    return () => window.clearInterval(timer);
  }, [open, working, refresh]);

  // Input is sent in order, so typing can't arrive scrambled.
  const queue = useRef(Promise.resolve());
  const send = (input: BrowserInput) => {
    queue.current = queue.current.then(async () => {
      await attempt(api.browserInput(input));
      await refresh();
    });
  };

  const go = async () => {
    if (!address.trim()) return;
    setBusy(true);
    editing.current = false;
    await attempt(api.browserOpen(address.trim()));
    await refresh();
    setBusy(false);
  };

  const point = (event: React.MouseEvent<HTMLImageElement>) => {
    const box = event.currentTarget.getBoundingClientRect();
    return {
      x: Math.round(((event.clientX - box.left) / box.width) * view!.width),
      y: Math.round(((event.clientY - box.top) / box.height) * view!.height),
    };
  };

  const scrolled = useRef({ total: 0, timer: 0 });

  return (
    <div className="flex min-h-0 flex-1 flex-col">
      <form
        className="flex h-11 shrink-0 items-center gap-1 border-b px-2"
        onSubmit={(e) => {
          e.preventDefault();
          void go();
        }}
      >
        <IconButton label="Back" type="button" disabled={!view} onClick={() => send({ type: "back" })}>
          <ArrowLeft />
        </IconButton>
        <IconButton label="Reload" type="button" disabled={!view} onClick={() => send({ type: "reload" })}>
          <RotateCw className={busy ? "animate-spin" : undefined} />
        </IconButton>
        <input
          value={address}
          onChange={(e) => {
            editing.current = true;
            setAddress(e.target.value);
          }}
          onFocus={(e) => e.target.select()}
          onBlur={() => (editing.current = false)}
          placeholder="Search or enter an address"
          aria-label="Address"
          className="h-7 min-w-0 flex-1 rounded-md border bg-background px-2.5 text-xs outline-none focus:ring-2 focus:ring-ring/50"
        />
        <IconButton
          label="Close the browser"
          type="button"
          disabled={!view}
          onClick={() => void attempt(api.browserClose()).then(() => refresh())}
        >
          <Power />
        </IconButton>
      </form>
      {view ? (
        <div className="min-h-0 flex-1 overflow-auto p-2">
          <div
            tabIndex={0}
            role="application"
            aria-label="Model browser. Click to interact; typing goes to the page."
            className="rounded-lg outline-none focus-visible:ring-2 focus-visible:ring-ring"
            onKeyDown={(e) => {
              if (e.ctrlKey || e.metaKey || e.altKey) return;
              if (SPECIAL_KEYS.has(e.key)) send({ type: "key", key: e.key });
              else if (e.key.length === 1) send({ type: "text", text: e.key });
              else return;
              e.preventDefault();
              e.stopPropagation();
            }}
            onPaste={(e) => send({ type: "text", text: e.clipboardData.getData("text") })}
          >
            <img
              src={view.image}
              alt={view.title || "Page"}
              draggable={false}
              className="w-full cursor-pointer rounded-lg border bg-white"
              onClick={(e) => {
                (e.currentTarget.parentElement as HTMLElement).focus();
                send({ type: "click", ...point(e) });
              }}
              onWheel={(e) => {
                const at = point(e);
                const s = scrolled.current;
                s.total += e.deltaY;
                window.clearTimeout(s.timer);
                s.timer = window.setTimeout(() => {
                  send({ type: "scroll", ...at, deltaY: s.total });
                  s.total = 0;
                }, 120);
              }}
            />
          </div>
          <p className="selectable mt-2 truncate px-1 text-xs text-muted-foreground">{view.title}</p>
          <p className="px-1 pt-1 text-[11px] leading-relaxed text-muted-foreground">
            {headless
              ? "This is the model's own browser, separate from yours. Click and type here to help it. To use a real window, turn off background mode in Settings."
              : "The model's browser is open in its own window, separate from your browser."}
          </p>
        </div>
      ) : (
        <Empty icon={<Globe />} title="The browser is closed">
          It opens when your model needs the web, or when you enter an address. It has its own profile, so it never sees your sign-ins or
          history.
        </Empty>
      )}
    </div>
  );
}
