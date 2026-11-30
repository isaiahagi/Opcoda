import { Trash2 } from "lucide-react";
import { useState } from "react";
import { IconButton, useDraft } from "@/components/shared";
import { Input } from "@/components/ui/input";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import { Slider } from "@/components/ui/slider";
import { Textarea } from "@/components/ui/textarea";
import { findModel, useApp } from "@/store/app";
import { Group, Row, Stack } from "./layout";

const CONTEXT_SIZES = [4096, 8192, 16384, 32768, 65536, 131072];

function ModelInstructions({ modelKey, onRemove }: { modelKey: string; onRemove: () => void }) {
  const value = useApp((s) => s.settings.instructions.perModel[modelKey] ?? "");
  const update = useApp((s) => s.update);
  const draft = useDraft(value, (v) =>
    void update((s) => {
      if (v.trim()) s.instructions.perModel[modelKey] = v;
      else delete s.instructions.perModel[modelKey];
    }),
  );
  const [provider, ...model] = modelKey.split("/");
  const providerName = useApp((s) => s.settings.providers.find((p) => p.id === provider)?.name ?? provider);
  return (
    <div className="space-y-1.5">
      <div className="flex items-center gap-2">
        <label htmlFor={`pm-${modelKey}`} className="min-w-0 flex-1 truncate text-[13px] font-medium">
          {model.join("/")} <span className="font-normal text-muted-foreground">on {providerName}</span>
        </label>
        <IconButton label="Remove these instructions" onClick={onRemove}>
          <Trash2 />
        </IconButton>
      </div>
      <Textarea id={`pm-${modelKey}`} {...draft} rows={3} placeholder="Instructions only this model receives" />
    </div>
  );
}

export function Instructions() {
  const settings = useApp((s) => s.settings);
  const providers = useApp((s) => s.providers);
  const update = useApp((s) => s.update);
  const [adding, setAdding] = useState<string[]>([]);
  const global = useDraft(settings.instructions.global, (v) => void update((s) => void (s.instructions.global = v)));
  const [temperature, setTemperature] = useState<number | null>(null);
  const steps = useDraft(String(settings.generation.maxSteps), (v) => {
    const n = Math.round(Number(v));
    if (n >= 1 && n <= 100) void update((s) => void (s.generation.maxSteps = n));
  });

  const keys = [...new Set([...Object.keys(settings.instructions.perModel), ...adding])];
  const available = providers.flatMap((p) => p.models.map((m) => `${p.status.providerId}/${m.id}`)).filter((k) => !keys.includes(k));
  const defaultInfo = findModel(providers, settings.defaultModel);

  return (
    <div className="space-y-5">
      <Group>
        <Stack title="Instructions for every model" description="Added to every chat. Be specific and brief; small models follow short instructions best." htmlFor="global">
          <Textarea
            id="global"
            {...global}
            rows={7}
            maxLength={12000}
            placeholder={"- Answer in plain English.\n- Ask before large changes.\n- Prefer TypeScript for new code."}
          />
        </Stack>
        <Stack title="Per-model instructions" description="Extra guidance for one model, added after the instructions above.">
          <div className="space-y-4">
            {keys.map((key) => (
              <ModelInstructions
                key={key}
                modelKey={key}
                onRemove={() => {
                  setAdding((a) => a.filter((k) => k !== key));
                  void update((s) => void delete s.instructions.perModel[key]);
                }}
              />
            ))}
            <Select value="" onValueChange={(key) => setAdding((a) => [...a, key])} disabled={!available.length}>
              <SelectTrigger className="w-full" aria-label="Add instructions for a model">
                <SelectValue placeholder={available.length ? "Add instructions for a model…" : "Start a model server to pick a model"} />
              </SelectTrigger>
              <SelectContent>
                {available.map((key) => (
                  <SelectItem key={key} value={key}>
                    {key.replace(/\//, " / ")}
                  </SelectItem>
                ))}
              </SelectContent>
            </Select>
          </div>
        </Stack>
      </Group>

      <Group>
        <Row title="Creativity" description="Lower is steadier and better for tool use.">
          <Slider
            aria-label="Temperature"
            className="w-40"
            min={0}
            max={1.5}
            step={0.05}
            value={[temperature ?? settings.generation.temperature]}
            onValueChange={([v]) => setTemperature(v)}
            onValueCommit={([v]) => {
              setTemperature(null);
              void update((s) => void (s.generation.temperature = v));
            }}
          />
          <span className="w-9 text-right text-xs tabular-nums text-muted-foreground">
            {(temperature ?? settings.generation.temperature).toFixed(2)}
          </span>
        </Row>
        <Row
          title="Context length"
          description={
            <>
              How much of the chat a model can see. More uses more memory. Used by Ollama; LM Studio and Unsloth set their own when
              loading a model.
              {defaultInfo?.contextLength ? ` Your default model supports up to ${defaultInfo.contextLength.toLocaleString()}.` : ""}
            </>
          }
        >
          <Select
            value={String(settings.generation.contextLength)}
            onValueChange={(v) => void update((s) => void (s.generation.contextLength = Number(v)))}
          >
            <SelectTrigger className="w-32" aria-label="Context length">
              <SelectValue />
            </SelectTrigger>
            <SelectContent>
              {[...new Set([...CONTEXT_SIZES, settings.generation.contextLength])]
                .sort((a, b) => a - b)
                .map((n) => (
                  <SelectItem key={n} value={String(n)}>
                    {n.toLocaleString()}
                  </SelectItem>
                ))}
            </SelectContent>
          </Select>
        </Row>
        <Row title="Steps per message" description="How many actions a model may take before it pauses." htmlFor="max-steps">
          <Input id="max-steps" type="number" min={1} max={100} {...steps} className="w-24" />
        </Row>
      </Group>
    </div>
  );
}
