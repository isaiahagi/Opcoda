import { ArrowRight } from "lucide-react";
import { useState } from "react";
import { Logo } from "@/components/logo";
import { KIND_INFO, StartButton, StatusPill, WebsiteLink } from "@/components/models/common";
import { ThemePicker } from "@/components/settings/appearance";
import { Button } from "@/components/ui/button";
import { Dialog, DialogContent, DialogDescription, DialogTitle } from "@/components/ui/dialog";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { useApp } from "@/store/app";

/** Shown once: name, theme and a look at which model apps are here. */
export function Onboarding() {
  const profile = useApp((s) => s.settings.profile);
  const configs = useApp((s) => s.settings.providers);
  const providers = useApp((s) => s.providers);
  const [name, setName] = useState(profile.name);

  const finish = () =>
    void useApp.getState().update((s) => {
      s.profile.name = name.trim();
      s.onboarded = true;
    });

  return (
    <Dialog open>
      <DialogContent
        showCloseButton={false}
        className="max-h-[92vh] gap-5 overflow-y-auto sm:max-w-xl"
        onEscapeKeyDown={(e) => e.preventDefault()}
        onInteractOutside={(e) => e.preventDefault()}
      >
        <div className="flex items-center gap-3.5">
          <Logo className="size-11" />
          <div>
            <DialogTitle className="text-lg">Welcome to Opcoda</DialogTitle>
            <DialogDescription>Give your local models files to work in and a browser of their own.</DialogDescription>
          </div>
        </div>
        <form
          className="space-y-5"
          onSubmit={(e) => {
            e.preventDefault();
            finish();
          }}
        >
          <div className="space-y-1.5">
            <Label htmlFor="welcome-name">What should models call you?</Label>
            <Input id="welcome-name" autoFocus value={name} onChange={(e) => setName(e.target.value)} placeholder="Your name (optional)" maxLength={60} />
          </div>
          <ThemePicker />
          <div>
            <p className="mb-1.5 text-sm font-medium">Model apps</p>
            <ul className="divide-y rounded-xl border">
              {configs
                .filter((c) => c.kind !== "openai")
                .map((config) => {
                  const status = providers.find((p) => p.status.providerId === config.id)?.status;
                  return (
                    <li key={config.id} className="flex h-12 items-center gap-2.5 px-3.5 text-[13px]">
                      <span className="font-medium">{config.name}</span>
                      <StatusPill status={status} />
                      <span className="flex-1" />
                      {status?.canStart && <StartButton providerId={config.id} name="" variant="outline" />}
                      {status && !status.installed && <WebsiteLink url={KIND_INFO[config.kind].website}>Get it</WebsiteLink>}
                    </li>
                  );
                })}
            </ul>
          </div>
          <p className="text-xs leading-relaxed text-muted-foreground">
            By default a model works inside a sandbox folder and asks before it changes anything.
          </p>
          <Button type="submit" className="w-full">
            Get started <ArrowRight />
          </Button>
        </form>
      </DialogContent>
    </Dialog>
  );
}
