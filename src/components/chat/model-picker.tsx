import { Check, ChevronDown, Download, Plug, RefreshCw, Search } from "lucide-react";
import { useState } from "react";
import { Button } from "@/components/ui/button";
import { Popover, PopoverContent, PopoverTrigger } from "@/components/ui/popover";
import { formatBytes, shortModelName } from "@/lib/format";
import type { ModelRef } from "@/lib/types";
import { cn } from "@/lib/utils";
import { findModel, useApp } from "@/store/app";

export function ModelPicker({ value, onPick }: { value: ModelRef | null; onPick: (model: ModelRef) => void }) {
  const [open, setOpen] = useState(false);
  const [query, setQuery] = useState("");
  const providers = useApp((s) => s.providers);
  const configs = useApp((s) => s.settings.providers);
  const scanning = useApp((s) => s.scanning);
  const scanned = useApp((s) => s.scanned);
  const missing = value !== null && scanned && !findModel(providers, value);
  const wanted = query.trim().toLowerCase();
  const total = providers.reduce((n, p) => n + p.models.length, 0);

  return (
    <Popover
      open={open}
      onOpenChange={(next) => {
        setOpen(next);
        if (next) {
          setQuery("");
          void useApp.getState().scan();
        }
      }}
    >
      <PopoverTrigger asChild>
        <Button variant="ghost" size="sm" className="max-w-64 gap-1.5 font-normal" aria-label="Choose a model">
          {missing && <span className="size-1.5 shrink-0 rounded-full bg-warning" title="This model is not available right now" />}
          <span className="truncate">{value ? shortModelName(value.model) : "Choose a model"}</span>
          <ChevronDown className="text-muted-foreground" />
        </Button>
      </PopoverTrigger>
      <PopoverContent align="end" side="top" className="w-96 p-0">
        {total > 6 && (
          <label className="flex items-center gap-2 border-b px-3">
            <Search className="size-3.5 text-muted-foreground" />
            <input
              autoFocus
              value={query}
              onChange={(e) => setQuery(e.target.value)}
              placeholder="Search models"
              aria-label="Search models"
              className="h-10 min-w-0 flex-1 bg-transparent text-sm outline-none"
            />
          </label>
        )}
        <div className="max-h-80 overflow-y-auto p-1.5">
          {providers.map((provider) => {
            const config = configs.find((c) => c.id === provider.status.providerId);
            if (!config) return null;
            const models = provider.models.filter((m) => m.id.toLowerCase().includes(wanted));
            const offline = provider.status.state === "stopped";
            // Don't clutter the list with apps that aren't there.
            if (offline && !provider.status.installed) return null;
            if (wanted && !models.length) return null;
            return (
              <section key={config.id} className="mb-1">
                <h3 className="flex items-center gap-2 px-2 py-1.5 text-[11px] font-medium text-muted-foreground">
                  <span
                    className={cn(
                      "size-1.5 rounded-full",
                      provider.status.state === "running" ? "bg-success" : offline ? "bg-muted-foreground/40" : "bg-warning",
                    )}
                  />
                  {config.name}
                </h3>
                {models.map((model) => {
                  const selected = value?.providerId === config.id && value.model === model.id;
                  return (
                    <button
                      type="button"
                      key={model.id}
                      onClick={() => {
                        onPick({ providerId: config.id, model: model.id });
                        setOpen(false);
                      }}
                      className="flex w-full items-center gap-2 rounded-md px-2 py-1.5 text-left text-[13px] hover:bg-accent focus-visible:bg-accent focus-visible:outline-none"
                    >
                      <Check className={cn("size-3.5 shrink-0 text-brand", !selected && "invisible")} />
                      <span className="min-w-0 flex-1 truncate" title={model.id}>
                        {model.id.replace(/^hf\.co\//, "")}
                      </span>
                      {model.supportsTools === false && <span className="text-[10px] text-muted-foreground">chat only</span>}
                      {model.loaded && <span className="text-[10px] text-success">loaded</span>}
                      {model.sizeBytes ? (
                        <span className="shrink-0 text-[11px] tabular-nums text-muted-foreground">{formatBytes(model.sizeBytes)}</span>
                      ) : null}
                    </button>
                  );
                })}
                {!models.length && (
                  <p className="px-2 pb-1.5 text-xs text-muted-foreground">
                    {offline
                      ? "Not running. Start it in Connections."
                      : provider.status.state === "needsKey"
                        ? "Needs an API key. Add it in Connections."
                        : (provider.error ?? "No models yet.")}
                  </p>
                )}
              </section>
            );
          })}
          {!providers.length && <p className="p-3 text-center text-xs text-muted-foreground">Looking for model apps…</p>}
        </div>
        <div className="flex items-center gap-1 border-t p-1.5">
          <Button variant="ghost" size="sm" onClick={() => (setOpen(false), useApp.getState().showModels("discover"))}>
            <Download /> Get models
          </Button>
          <Button variant="ghost" size="sm" onClick={() => (setOpen(false), useApp.getState().showModels("connections"))}>
            <Plug /> Connections
          </Button>
          <span className="flex-1" />
          <Button variant="ghost" size="icon-sm" aria-label="Refresh models" onClick={() => void useApp.getState().scan()}>
            <RefreshCw className={cn(scanning && "animate-spin")} />
          </Button>
        </div>
      </PopoverContent>
    </Popover>
  );
}
