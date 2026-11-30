import { FolderInput, RotateCcw } from "lucide-react";
import { useState } from "react";
import { ToolSwitches } from "@/components/chat/workspace-controls";
import { Confirm, type ConfirmRequest, useDraft } from "@/components/shared";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import { api, attempt, pickFolder } from "@/lib/api";
import { APPROVAL_MODES, SCOPES } from "@/lib/permissions";
import type { ApprovalMode, Scope } from "@/lib/types";
import { useApp } from "@/store/app";
import { Group, Row, Stack } from "./layout";

export function SandboxSection() {
  const sandbox = useApp((s) => s.settings.sandbox);
  const defaultFolder = useApp((s) => s.defaultFolder);
  const update = useApp((s) => s.update);
  const [confirm, setConfirm] = useState<ConfirmRequest | null>(null);
  const timeout = useDraft(String(sandbox.commandTimeoutSecs), (v) => {
    const n = Math.round(Number(v));
    if (n >= 5 && n <= 600) void update((s) => void (s.sandbox.commandTimeoutSecs = n));
  });

  const setFolder = async (folder: string) => {
    await update((s) => void (s.sandbox.defaultFolder = folder));
    const boot = await attempt(api.bootstrap());
    if (boot) useApp.setState({ defaultFolder: boot.defaultFolder });
  };

  /** Ask before making a riskier choice the default. */
  const guarded = (risky: boolean, title: string, apply: () => void) =>
    risky ? setConfirm({ title, description: "Every new chat will start this way.", action: "Make it the default", destructive: true, onConfirm: apply }) : apply();

  return (
    <div className="space-y-5">
      <Group>
        <Row title="Working folder" description={<span className="selectable break-all">{sandbox.defaultFolder || defaultFolder}</span>}>
          <Button size="sm" variant="outline" onClick={() =>
              void pickFolder("Choose the default working folder").then(async (f) => {
                if (f) await setFolder(f);
              })
            }>
            <FolderInput /> Choose
          </Button>
          {sandbox.defaultFolder && (
            <Button size="sm" variant="ghost" onClick={() => void setFolder("")}>
              <RotateCcw /> Built-in
            </Button>
          )}
        </Row>
        <Row title="Access" description={SCOPES.find((s) => s.value === sandbox.defaultScope)?.description}>
          <Select
            value={sandbox.defaultScope}
            onValueChange={(v: Scope) =>
              guarded(v === "computer", "Give new chats your whole computer?", () => void update((s) => void (s.sandbox.defaultScope = v)))
            }
          >
            <SelectTrigger className="w-44" aria-label="Default access">
              <SelectValue />
            </SelectTrigger>
            <SelectContent>
              {SCOPES.map((s) => (
                <SelectItem key={s.value} value={s.value}>
                  {s.label}
                </SelectItem>
              ))}
            </SelectContent>
          </Select>
        </Row>
        <Row title="Approvals" description={APPROVAL_MODES.find((m) => m.value === sandbox.defaultApproval)?.description}>
          <Select
            value={sandbox.defaultApproval}
            onValueChange={(v: ApprovalMode) =>
              guarded(v === "full", "Start new chats with full access?", () => void update((s) => void (s.sandbox.defaultApproval = v)))
            }
          >
            <SelectTrigger className="w-44" aria-label="Default approvals">
              <SelectValue />
            </SelectTrigger>
            <SelectContent>
              {APPROVAL_MODES.map((m) => (
                <SelectItem key={m.value} value={m.value}>
                  {m.label}
                </SelectItem>
              ))}
            </SelectContent>
          </Select>
        </Row>
        <Row title="Command time limit" description="Seconds before a terminal command is stopped." htmlFor="timeout">
          <Input id="timeout" type="number" min={5} max={600} {...timeout} className="w-24" />
        </Row>
      </Group>
      <Group>
        <Stack title="Tools in new chats">
          <ToolSwitches value={sandbox.defaultTools} onChange={(tools) => void update((s) => void (s.sandbox.defaultTools = tools))} />
        </Stack>
      </Group>
      <p className="text-[13px] leading-relaxed text-muted-foreground">
        The folder sandbox applies to file tools and local pages in the browser. Terminal commands run with your Windows permissions and
        can reach beyond the folder, so read them before approving. System folders and Opcoda's own settings are always protected from
        file tools.
      </p>
      <Confirm request={confirm} onClose={() => setConfirm(null)} />
    </div>
  );
}
