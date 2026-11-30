import { Check, Download, LoaderCircle } from "lucide-react";
import { useState } from "react";
import { toast } from "sonner";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { api, attempt } from "@/lib/api";
import { CATALOG, type CatalogModel, fitFor } from "@/lib/catalog";
import { cn } from "@/lib/utils";
import { useApp } from "@/store/app";
import { FitPill, KIND_INFO, Pill, StartButton, WebsiteLink } from "./common";

const CATEGORIES = ["All", "Small & fast", "General", "Coding", "Reasoning"] as const;

async function start(action: ReturnType<typeof api.downloadOllama>) {
  const download = await attempt(action);
  if (download) {
    useApp.getState().upsertDownload(download);
    toast.info(`Downloading ${download.name}`);
  }
}

function Card({ model, ready }: { model: CatalogModel; ready: boolean }) {
  const memory = useApp((s) => s.totalMemoryBytes);
  const installed = useApp((s) =>
    s.providers.some((p) => p.status.providerId === "ollama" && p.models.some((m) => m.id === model.id || m.id === `${model.id}:latest`)),
  );
  const downloading = useApp((s) => s.downloads.some((d) => d.name === model.id && d.status === "downloading"));
  return (
    <li className="flex flex-col rounded-xl border bg-card p-4 transition-colors hover:border-ring/40">
      <div className="flex items-start justify-between gap-2">
        <div className="min-w-0">
          <h3 className="truncate text-sm font-semibold">{model.title}</h3>
          <p className="selectable truncate font-mono text-[11px] text-muted-foreground">{model.id}</p>
        </div>
        <FitPill fit={fitFor(model.gigabytes, memory)} />
      </div>
      <p className="mt-2 flex-1 text-[13px] leading-relaxed text-muted-foreground">{model.description}</p>
      <div className="mt-3 flex flex-wrap items-center gap-1.5">
        {model.tools && <Pill>Tools</Pill>}
        {model.thinking && <Pill>Thinking</Pill>}
        {model.vision && <Pill>Vision</Pill>}
        <span className="flex-1" />
        {installed ? (
          <span className="flex h-8 items-center gap-1.5 text-xs font-medium text-success">
            <Check className="size-3.5" /> Installed
          </span>
        ) : (
          <Button size="sm" variant="outline" disabled={!ready || downloading} onClick={() => void start(api.downloadOllama(model.id))}>
            {downloading ? <LoaderCircle className="animate-spin" /> : <Download />}
            {downloading ? "Downloading" : `${model.gigabytes} GB`}
          </Button>
        )}
      </div>
    </li>
  );
}

function ByName() {
  const [name, setName] = useState("");
  const [via, setVia] = useState<"ollama" | "lmstudio">("ollama");
  const lmstudio = useApp((s) => s.providers.some((p) => p.status.providerId === "lmstudio" && p.status.state === "running"));
  const target = lmstudio ? via : "ollama";
  return (
    <form
      className="rounded-xl border bg-card p-4"
      onSubmit={(e) => {
        e.preventDefault();
        if (!name.trim()) return;
        void start(target === "ollama" ? api.downloadOllama(name) : api.downloadLmStudio(name)).then(() => setName(""));
      }}
    >
      <label htmlFor="by-name" className="text-sm font-medium">
        Download any model by name
      </label>
      <p className="mt-0.5 text-xs text-muted-foreground">
        {target === "ollama"
          ? "An Ollama library name such as qwen3:8b, or a Hugging Face build such as hf.co/owner/model-GGUF:Q4_K_M."
          : "An LM Studio catalog name such as openai/gpt-oss-20b, or a full Hugging Face address."}
      </p>
      <div className="mt-2.5 flex flex-wrap gap-2">
        {lmstudio && (
          <div className="flex gap-0.5 rounded-lg bg-muted p-0.5" role="radiogroup" aria-label="Download with">
            {(["ollama", "lmstudio"] as const).map((v) => (
              <button
                type="button"
                role="radio"
                aria-checked={via === v}
                key={v}
                onClick={() => setVia(v)}
                className={cn("rounded-md px-2.5 text-xs font-medium text-muted-foreground", via === v && "bg-background text-foreground shadow-sm")}
              >
                {v === "ollama" ? "Ollama" : "LM Studio"}
              </button>
            ))}
          </div>
        )}
        <Input id="by-name" value={name} onChange={(e) => setName(e.target.value)} placeholder="model name" className="min-w-52 flex-1" spellCheck={false} />
        <Button type="submit" disabled={!name.trim()}>
          <Download /> Download
        </Button>
      </div>
    </form>
  );
}

export function Discover() {
  const [category, setCategory] = useState<(typeof CATEGORIES)[number]>("All");
  const ollama = useApp((s) => s.providers.find((p) => p.status.providerId === "ollama"));
  const ready = ollama?.status.state === "running";
  const memory = useApp((s) => s.totalMemoryBytes);
  const shown = CATALOG.filter((m) => category === "All" || m.category === category);

  return (
    <div className="space-y-4">
      {!ready && (
        <div className="flex flex-wrap items-center gap-3 rounded-xl border border-warning/40 bg-warning/8 p-3.5 text-[13px]">
          <p className="min-w-0 flex-1">
            These downloads go through Ollama,{" "}
            {ollama?.status.installed ? "which isn't running." : "which wasn't found on this PC."}
          </p>
          {ollama?.status.canStart ? (
            <StartButton providerId="ollama" name="Ollama" />
          ) : (
            !ollama?.status.installed && <WebsiteLink url={KIND_INFO.ollama.website}>Get Ollama</WebsiteLink>
          )}
        </div>
      )}
      <ByName />
      <div className="flex flex-wrap items-center gap-1.5">
        {CATEGORIES.map((c) => (
          <button
            type="button"
            key={c}
            aria-pressed={category === c}
            onClick={() => setCategory(c)}
            className={cn(
              "h-7 rounded-full border px-3 text-xs font-medium text-muted-foreground transition-colors hover:text-foreground",
              category === c && "border-transparent bg-primary text-primary-foreground hover:text-primary-foreground",
            )}
          >
            {c}
          </button>
        ))}
        <span className="ml-auto text-xs text-muted-foreground">
          This PC has {Math.round(memory / 1024 ** 3)} GB of memory
        </span>
      </div>
      <ul className="grid gap-3 md:grid-cols-2">
        {shown.map((model) => (
          <Card key={model.id} model={model} ready={ready} />
        ))}
      </ul>
    </div>
  );
}
