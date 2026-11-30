import { ChevronRight, Download, ExternalLink, Heart, LoaderCircle, Lock, Search } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { toast } from "sonner";
import { Empty, IconButton } from "@/components/shared";
import { Button } from "@/components/ui/button";
import { DropdownMenu, DropdownMenuContent, DropdownMenuItem, DropdownMenuTrigger } from "@/components/ui/dropdown-menu";
import { Input } from "@/components/ui/input";
import { api, attempt, errorText, openExternal, pickFolder } from "@/lib/api";
import { fitFor } from "@/lib/catalog";
import { formatBytes, formatCount } from "@/lib/format";
import type { Download as DownloadItem, HfModel, HfVariant } from "@/lib/types";
import { cn } from "@/lib/utils";
import { useApp } from "@/store/app";
import { FitPill, Pill } from "./common";

async function track(action: Promise<DownloadItem>) {
  const download = await attempt(action);
  if (download) {
    useApp.getState().upsertDownload(download);
    toast.info(`Downloading ${download.name}`);
  }
}

function VariantRow({ repo, variant }: { repo: string; variant: HfVariant }) {
  const memory = useApp((s) => s.totalMemoryBytes);
  const ollama = useApp((s) => s.providers.some((p) => p.status.providerId === "ollama" && p.status.state === "running"));
  const label = `${repo.split("/")[1]} ${variant.quantization ?? variant.name}`;

  return (
    <li className="flex items-center gap-3 py-2 pr-3 pl-10">
      <div className="min-w-0 flex-1">
        <p className="selectable truncate text-[13px]" title={variant.files.map((f) => f.path).join("\n")}>
          {variant.name}
        </p>
        <p className="text-xs text-muted-foreground">
          {formatBytes(variant.size)}
          {variant.files.length > 1 && ` · ${variant.files.length} parts`}
          {variant.projector && " · vision add-on for another file"}
        </p>
      </div>
      {variant.quantization && <Pill>{variant.quantization}</Pill>}
      {!variant.projector && <FitPill fit={fitFor(variant.size / 1e9, memory)} />}
      <DropdownMenu>
        <DropdownMenuTrigger asChild>
          <Button size="sm" variant="outline">
            <Download /> Get
          </Button>
        </DropdownMenuTrigger>
        <DropdownMenuContent align="end" className="w-60">
          {variant.ollamaModel && (
            <DropdownMenuItem disabled={!ollama} onSelect={() => void track(api.downloadOllama(variant.ollamaModel!))}>
              Add to Ollama{!ollama && " (not running)"}
            </DropdownMenuItem>
          )}
          <DropdownMenuItem onSelect={() => void track(api.downloadFiles(repo, label, variant.files, { to: "lmStudio" }))}>
            Save for LM Studio
          </DropdownMenuItem>
          <DropdownMenuItem
            onSelect={() =>
              void pickFolder("Save the model file to").then(async (path) => {
                if (path) await track(api.downloadFiles(repo, label, variant.files, { to: "folder", path }));
              })
            }
          >
            Save to a folder (for Unsloth and others)…
          </DropdownMenuItem>
        </DropdownMenuContent>
      </DropdownMenu>
    </li>
  );
}

function RepoRow({ model }: { model: HfModel }) {
  const [open, setOpen] = useState(false);
  const [variants, setVariants] = useState<HfVariant[] | null>(null);
  const [error, setError] = useState<string | null>(null);

  const toggle = () => {
    setOpen((o) => !o);
    if (!variants) {
      setError(null);
      api.modelFiles(model.id).then(setVariants, (e) => setError(errorText(e)));
    }
  };

  return (
    <li className="border-b last:border-b-0">
      <div className="flex items-center gap-1 pr-2">
        <button type="button" onClick={toggle} aria-expanded={open} className="flex min-w-0 flex-1 items-center gap-2.5 py-3 pl-3.5 text-left">
          <ChevronRight className={cn("size-4 shrink-0 text-muted-foreground transition-transform", open && "rotate-90")} />
          <span className="min-w-0 flex-1">
            <span className="block truncate text-[13px] font-medium">{model.id}</span>
            <span className="flex items-center gap-3 text-xs text-muted-foreground">
              <span className="flex items-center gap-1">
                <Download className="size-3" /> {formatCount(model.downloads)}
              </span>
              <span className="flex items-center gap-1">
                <Heart className="size-3" /> {formatCount(model.likes)}
              </span>
              {model.pipeline && <span>{model.pipeline}</span>}
            </span>
          </span>
          {model.gated && (
            <Pill tone="warn" title="Needs approval on Hugging Face">
              <Lock className="size-3" /> Gated
            </Pill>
          )}
        </button>
        <IconButton label="Open on Hugging Face" onClick={() => openExternal(`https://huggingface.co/${model.id}`)}>
          <ExternalLink />
        </IconButton>
      </div>
      {open && (
        <div className="border-t bg-background/50">
          {error ? (
            <p className="selectable px-10 py-3 text-xs text-destructive">{error}</p>
          ) : !variants ? (
            <p className="flex items-center gap-2 px-10 py-3 text-xs text-muted-foreground">
              <LoaderCircle className="size-3.5 animate-spin" /> Listing files…
            </p>
          ) : variants.length ? (
            <ul className="divide-y">
              {variants.map((v) => (
                <VariantRow key={v.files[0].path} repo={model.id} variant={v} />
              ))}
            </ul>
          ) : (
            <p className="px-10 py-3 text-xs text-muted-foreground">No GGUF files here.</p>
          )}
        </div>
      )}
    </li>
  );
}

export function HuggingFace() {
  const [query, setQuery] = useState("");
  const [results, setResults] = useState<HfModel[] | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [loading, setLoading] = useState(false);
  const latest = useRef(0);

  useEffect(() => {
    // Wait for typing to pause, and ignore answers to older searches.
    const request = ++latest.current;
    const timer = setTimeout(
      () => {
        setLoading(true);
        api.searchModels(query).then(
          (list) => request === latest.current && (setResults(list), setError(null), setLoading(false)),
          (e) => request === latest.current && (setError(errorText(e)), setLoading(false)),
        );
      },
      query ? 450 : 0,
    );
    return () => clearTimeout(timer);
  }, [query]);

  return (
    <div className="space-y-3">
      <div className="relative">
        <Search className="absolute top-1/2 left-3 size-4 -translate-y-1/2 text-muted-foreground" />
        <Input
          value={query}
          onChange={(e) => setQuery(e.target.value)}
          placeholder="Search GGUF models on Hugging Face"
          aria-label="Search Hugging Face"
          className="h-10 pl-9"
          spellCheck={false}
        />
        {loading && <LoaderCircle className="absolute top-1/2 right-3 size-4 -translate-y-1/2 animate-spin text-muted-foreground" />}
      </div>
      <p className="text-xs text-muted-foreground">
        Anyone can publish on Hugging Face, so prefer publishers you know. Q4_K_M is a good balance of size and quality.
      </p>
      {error ? (
        <Empty title="Search failed">{error}</Empty>
      ) : results?.length ? (
        <ul className="overflow-hidden rounded-xl border bg-card">
          {results.map((model) => (
            <RepoRow key={model.id} model={model} />
          ))}
        </ul>
      ) : (
        results && <Empty title="No matching models">Try a shorter search, such as a model family name.</Empty>
      )}
    </div>
  );
}
