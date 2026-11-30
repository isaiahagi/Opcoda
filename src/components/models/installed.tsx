import { Box, MessageSquarePlus, Trash2 } from "lucide-react";
import { useState } from "react";
import { Confirm, type ConfirmRequest, Empty, IconButton } from "@/components/shared";
import { Button } from "@/components/ui/button";
import { api, attempt } from "@/lib/api";
import { formatBytes, formatCount } from "@/lib/format";
import type { ModelInfo, ModelRef } from "@/lib/types";
import { useApp } from "@/store/app";
import { useChat } from "@/store/chat";
import { KIND_INFO, Pill, StartButton, StatusPill, WebsiteLink } from "./common";

async function chatWith(model: ModelRef) {
  await useApp.getState().update((s) => void (s.defaultModel = model));
  const id = await useChat.getState().newChat();
  if (id) await useChat.getState().configure(id, { model });
}

function ModelRow({ model, providerId, onDelete }: { model: ModelInfo; providerId: string; onDelete?: () => void }) {
  const isDefault = useApp((s) => s.settings.defaultModel?.providerId === providerId && s.settings.defaultModel.model === model.id);
  const facts = [
    model.sizeBytes ? formatBytes(model.sizeBytes) : null,
    model.parameters,
    model.quantization,
    model.contextLength ? `${formatCount(model.contextLength)} context` : null,
  ].filter(Boolean);
  return (
    <li className="flex items-center gap-3 px-3.5 py-3">
      <Box className="size-4 shrink-0 text-muted-foreground" />
      <div className="min-w-0 flex-1">
        <p className="selectable truncate text-[13px] font-medium" title={model.id}>
          {model.id}
        </p>
        <p className="truncate text-xs text-muted-foreground">{facts.join(" · ") || "Details not reported"}</p>
      </div>
      <div className="hidden items-center gap-1.5 sm:flex">
        {isDefault && <Pill tone="brand">Default</Pill>}
        {model.loaded && <Pill tone="good">Loaded</Pill>}
        {model.supportsTools === true && <Pill title="Can use files, terminal and browser reliably">Tools</Pill>}
        {model.supportsTools === false && <Pill tone="warn" title="Tool use is emulated and less reliable">No tools</Pill>}
        {model.vision && <Pill>Vision</Pill>}
      </div>
      <Button size="sm" variant="outline" onClick={() => void chatWith({ providerId, model: model.id })}>
        <MessageSquarePlus /> Chat
      </Button>
      {onDelete && (
        <IconButton label={`Delete ${model.id}`} onClick={onDelete} className="hover:text-destructive">
          <Trash2 />
        </IconButton>
      )}
    </li>
  );
}

export function Installed() {
  const providers = useApp((s) => s.providers);
  const configs = useApp((s) => s.settings.providers);
  const scanned = useApp((s) => s.scanned);
  const [confirm, setConfirm] = useState<ConfirmRequest | null>(null);

  if (!scanned) return <Empty title="Looking for your models…" />;
  if (!providers.length) {
    return (
      <Empty icon={<Box />} title="Every connection is turned off">
        Turn one on in the Connections tab.
      </Empty>
    );
  }

  // Show what works first.
  const ordered = [...providers].sort((a, b) => b.models.length - a.models.length);

  return (
    <div className="space-y-5">
      {ordered.map(({ status, models, error }) => {
        const config = configs.find((c) => c.id === status.providerId);
        if (!config) return null;
        return (
          <section key={config.id} className="overflow-hidden rounded-xl border bg-card">
            <header className="flex items-center gap-2.5 border-b px-3.5 py-2.5">
              <h2 className="text-sm font-semibold">{config.name}</h2>
              <StatusPill status={status} />
              <span className="flex-1" />
              {status.canStart && <StartButton providerId={config.id} name={config.name} />}
              {status.state === "needsKey" && (
                <Button size="sm" variant="outline" onClick={() => useApp.getState().showModels("connections")}>
                  Add key
                </Button>
              )}
            </header>
            {models.length ? (
              <ul className="divide-y">
                {models.map((model) => (
                  <ModelRow
                    key={model.id}
                    model={model}
                    providerId={config.id}
                    onDelete={
                      config.kind === "ollama"
                        ? () =>
                            setConfirm({
                              title: `Delete ${model.id}?`,
                              description: `This removes the model from Ollama${model.sizeBytes ? ` and frees about ${formatBytes(model.sizeBytes)}` : ""}. You can download it again later.`,
                              action: "Delete model",
                              destructive: true,
                              onConfirm: () =>
                                void attempt(api.deleteModel(config.id, model.id)).then(() => useApp.getState().scan()),
                            })
                        : undefined
                    }
                  />
                ))}
              </ul>
            ) : (
              <p className="px-3.5 py-4 text-[13px] text-muted-foreground">
                {error ??
                  (status.state === "running" ? (
                    "No models here yet."
                  ) : !status.installed && KIND_INFO[config.kind].website ? (
                    <>
                      Not found on this PC. <WebsiteLink url={KIND_INFO[config.kind].website}>Get {config.name}</WebsiteLink>
                    </>
                  ) : status.state === "needsKey" ? (
                    "Add the API key to see its models."
                  ) : (
                    "Start it to see its models."
                  ))}
              </p>
            )}
          </section>
        );
      })}
      <Confirm request={confirm} onClose={() => setConfirm(null)} />
    </div>
  );
}
