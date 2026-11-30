import { KeyRound, Plus, Trash2 } from "lucide-react";
import { useState } from "react";
import { toast } from "sonner";
import { Confirm, type ConfirmRequest, IconButton, useDraft } from "@/components/shared";
import { Button } from "@/components/ui/button";
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from "@/components/ui/dialog";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { Switch } from "@/components/ui/switch";
import { api, attempt } from "@/lib/api";
import type { ProviderConfig } from "@/lib/types";
import { useApp } from "@/store/app";
import { KIND_INFO, StartButton, StatusPill, WebsiteLink } from "./common";

async function saveAndScan(change: Parameters<ReturnType<typeof useApp.getState>["update"]>[0]) {
  await useApp.getState().update(change);
  await useApp.getState().scan();
}

async function saveKey(providerId: string, key: string) {
  const keys = await attempt(api.setApiKey(providerId, key));
  if (!keys) return false;
  useApp.getState().setKeys(keys);
  toast.success(key ? "API key saved" : "API key removed");
  await useApp.getState().scan();
  return true;
}

function ProviderCard({ provider, onRemove }: { provider: ProviderConfig; onRemove: () => void }) {
  const status = useApp((s) => s.providers.find((p) => p.status.providerId === provider.id));
  const hasKey = useApp((s) => s.keys.includes(provider.id));
  const [key, setKey] = useState("");
  const address = useDraft(
    provider.baseUrl,
    (baseUrl) => {
      if (baseUrl.trim() && baseUrl !== provider.baseUrl) {
        void saveAndScan((s) => {
          const target = s.providers.find((p) => p.id === provider.id);
          if (target) target.baseUrl = baseUrl;
        });
      }
    },
    1500,
  );
  const info = KIND_INFO[provider.kind];
  const custom = !["ollama", "lmstudio", "unsloth"].includes(provider.id);

  return (
    <section className="rounded-xl border bg-card p-4">
      <header className="flex items-center gap-2.5">
        <h2 className="text-sm font-semibold">{provider.name}</h2>
        {provider.enabled ? <StatusPill status={status?.status} /> : <span className="text-xs text-muted-foreground">Turned off</span>}
        <span className="flex-1" />
        {status?.status.canStart && <StartButton providerId={provider.id} name={provider.name} variant="outline" />}
        {custom && (
          <IconButton label={`Remove ${provider.name}`} onClick={onRemove} className="hover:text-destructive">
            <Trash2 />
          </IconButton>
        )}
        <Switch
          checked={provider.enabled}
          aria-label={`Use ${provider.name}`}
          onCheckedChange={(on) =>
            void saveAndScan((s) => {
              const target = s.providers.find((p) => p.id === provider.id);
              if (target) target.enabled = on;
            })
          }
        />
      </header>
      <p className="mt-1.5 text-[13px] leading-relaxed text-muted-foreground">
        {info.help} {info.website && <WebsiteLink url={info.website}>Website</WebsiteLink>}
      </p>
      {provider.enabled && (
        <div className="mt-3 grid gap-3 sm:grid-cols-2">
          <div className="space-y-1.5">
            <Label htmlFor={`url-${provider.id}`}>Server address</Label>
            <Input id={`url-${provider.id}`} {...address} spellCheck={false} className="font-mono text-xs" />
          </div>
          <form
            className="space-y-1.5"
            onSubmit={(e) => {
              e.preventDefault();
              if (key.trim()) void saveKey(provider.id, key).then((ok) => ok && setKey(""));
            }}
          >
            <Label htmlFor={`key-${provider.id}`}>
              API key {provider.kind !== "unsloth" && <span className="font-normal text-muted-foreground">(optional)</span>}
            </Label>
            {hasKey ? (
              <div className="flex h-9 items-center gap-2 rounded-md border px-3 text-xs text-muted-foreground">
                <KeyRound className="size-3.5 text-success" />
                <span className="flex-1">Saved in Windows Credential Manager</span>
                <Button type="button" size="xs" variant="ghost" onClick={() => void saveKey(provider.id, "")}>
                  Remove
                </Button>
              </div>
            ) : (
              <div className="flex gap-2">
                <Input
                  id={`key-${provider.id}`}
                  type="password"
                  autoComplete="off"
                  value={key}
                  onChange={(e) => setKey(e.target.value)}
                  placeholder={provider.kind === "unsloth" ? "sk-unsloth-…" : "None"}
                  className="font-mono text-xs"
                />
                <Button type="submit" variant="outline" disabled={!key.trim()}>
                  Save
                </Button>
              </div>
            )}
          </form>
        </div>
      )}
    </section>
  );
}

function AddServer({ open, onClose }: { open: boolean; onClose: () => void }) {
  const [name, setName] = useState("");
  const [url, setUrl] = useState("");
  return (
    <Dialog open={open} onOpenChange={(o) => !o && onClose()}>
      <DialogContent>
        <form
          className="contents"
          onSubmit={(e) => {
            e.preventDefault();
            if (!name.trim() || !url.trim()) return;
            const id = `custom-${crypto.randomUUID().slice(0, 8)}`;
            void saveAndScan((s) => void s.providers.push({ id, kind: "openai", name: name.trim(), baseUrl: url.trim(), enabled: true }));
            setName("");
            setUrl("");
            onClose();
          }}
        >
          <DialogHeader>
            <DialogTitle>Add a server</DialogTitle>
            <DialogDescription>
              Connect any OpenAI compatible server. If it isn't on this computer, your messages and file contents will be sent to it.
            </DialogDescription>
          </DialogHeader>
          <div className="space-y-3">
            <div className="space-y-1.5">
              <Label htmlFor="server-name">Name</Label>
              <Input id="server-name" autoFocus value={name} onChange={(e) => setName(e.target.value)} placeholder="llama.cpp" />
            </div>
            <div className="space-y-1.5">
              <Label htmlFor="server-url">Address</Label>
              <Input id="server-url" value={url} onChange={(e) => setUrl(e.target.value)} placeholder="http://127.0.0.1:8080" spellCheck={false} />
            </div>
          </div>
          <DialogFooter>
            <Button type="button" variant="outline" onClick={onClose}>
              Cancel
            </Button>
            <Button type="submit" disabled={!name.trim() || !url.trim()}>
              Add server
            </Button>
          </DialogFooter>
        </form>
      </DialogContent>
    </Dialog>
  );
}

export function Connections() {
  const providers = useApp((s) => s.settings.providers);
  const [adding, setAdding] = useState(false);
  const [confirm, setConfirm] = useState<ConfirmRequest | null>(null);
  return (
    <div className="space-y-3">
      {providers.map((provider) => (
        <ProviderCard
          key={provider.id}
          provider={provider}
          onRemove={() =>
            setConfirm({
              title: `Remove ${provider.name}?`,
              description: "Its address and API key are forgotten. The server itself isn't touched.",
              action: "Remove",
              destructive: true,
              onConfirm: () => void saveAndScan((s) => void (s.providers = s.providers.filter((p) => p.id !== provider.id))),
            })
          }
        />
      ))}
      <Button variant="outline" className="w-full border-dashed" onClick={() => setAdding(true)}>
        <Plus /> Add another server
      </Button>
      <AddServer open={adding} onClose={() => setAdding(false)} />
      <Confirm request={confirm} onClose={() => setConfirm(null)} />
    </div>
  );
}
