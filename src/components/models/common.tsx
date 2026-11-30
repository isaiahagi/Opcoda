import { LoaderCircle, Play } from "lucide-react";
import { useState } from "react";
import { Button } from "@/components/ui/button";
import { api, attempt, openExternal } from "@/lib/api";
import { type Fit } from "@/lib/catalog";
import type { ProviderKind, RuntimeStatus } from "@/lib/types";
import { cn } from "@/lib/utils";
import { useApp } from "@/store/app";

export const KIND_INFO: Record<ProviderKind, { website: string; help: string }> = {
  ollama: {
    website: "https://ollama.com/download",
    help: "Runs and downloads models. Opcoda can start it for you.",
  },
  lmstudio: {
    website: "https://lmstudio.ai",
    help: "Start the server in LM Studio's Developer tab. If you turned on authentication there, add the API token below.",
  },
  unsloth: {
    website: "https://unsloth.ai/docs/new/studio",
    help: "Load a model in Unsloth Studio first. Then create a key under Settings → API (it starts with sk-unsloth-) and paste it below.",
  },
  openai: {
    website: "",
    help: "Any server with an OpenAI compatible API, such as llama.cpp, vLLM or Jan.",
  },
};

export function Pill({ tone = "muted", children, title }: { tone?: "muted" | "good" | "warn" | "bad" | "brand"; children: React.ReactNode; title?: string }) {
  return (
    <span
      title={title}
      className={cn(
        "inline-flex h-5 shrink-0 items-center gap-1 rounded-full px-2 text-[11px] font-medium",
        tone === "muted" && "bg-muted text-muted-foreground",
        tone === "good" && "bg-success/14 text-success",
        tone === "warn" && "bg-warning/16 text-warning",
        tone === "bad" && "bg-destructive/12 text-destructive",
        tone === "brand" && "bg-brand-soft text-brand",
      )}
    >
      {children}
    </span>
  );
}

export function FitPill({ fit }: { fit: Fit }) {
  if (fit === "good") return <Pill tone="good" title="Should run well with your memory">Fits your PC</Pill>;
  if (fit === "tight") return <Pill tone="warn" title="Close other apps; replies may be slow">May be slow</Pill>;
  return <Pill tone="bad" title="Needs more memory than this PC has to spare">Too large</Pill>;
}

export function StatusPill({ status }: { status: RuntimeStatus | undefined }) {
  if (!status) return <Pill>Checking…</Pill>;
  if (status.state === "running") return <Pill tone="good">Running{status.version ? ` · ${status.version}` : ""}</Pill>;
  if (status.state === "needsKey") return <Pill tone="warn">Needs API key</Pill>;
  return <Pill>{status.installed ? "Not running" : "Not found"}</Pill>;
}

export function StartButton({ providerId, name, variant = "default" }: { providerId: string; name: string; variant?: "default" | "outline" }) {
  const [starting, setStarting] = useState(false);
  return (
    <Button
      size="sm"
      variant={variant}
      disabled={starting}
      onClick={() => {
        setStarting(true);
        void attempt(api.startRuntime(providerId))
          .then(() => useApp.getState().scan())
          .finally(() => setStarting(false));
      }}
    >
      {starting ? <LoaderCircle className="animate-spin" /> : <Play />}
      {starting ? "Starting…" : `Start ${name}`.trim()}
    </Button>
  );
}

export function WebsiteLink({ url, children }: { url: string; children: React.ReactNode }) {
  return (
    <button type="button" className="font-medium text-brand hover:underline" onClick={() => openExternal(url)}>
      {children}
    </button>
  );
}
