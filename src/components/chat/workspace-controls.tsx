import { ExternalLink, FileCog, Folder, FolderInput, Globe, Monitor, RotateCcw, Shield, ShieldAlert, ShieldCheck, SlidersHorizontal, Sparkles, SquareTerminal } from "lucide-react";
import { useState } from "react";
import { Confirm, type ConfirmRequest } from "@/components/shared";
import { Button } from "@/components/ui/button";
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuLabel,
  DropdownMenuRadioGroup,
  DropdownMenuRadioItem,
  DropdownMenuSeparator,
  DropdownMenuTrigger,
} from "@/components/ui/dropdown-menu";
import { Popover, PopoverContent, PopoverTrigger } from "@/components/ui/popover";
import { Switch } from "@/components/ui/switch";
import { api, attempt, pickFolder } from "@/lib/api";
import { baseName } from "@/lib/format";
import { APPROVAL_MODES, SCOPES, TOOL_LABELS } from "@/lib/permissions";
import type { ApprovalMode, Conversation, Scope, ToolToggles } from "@/lib/types";
import { cn } from "@/lib/utils";
import { useApp } from "@/store/app";
import { useChat } from "@/store/chat";

const chip = "h-8 gap-1.5 px-2.5 text-xs font-normal text-muted-foreground hover:text-foreground";

export function WorkspaceMenu({ chat }: { chat: Conversation }) {
  const configure = useChat((s) => s.configure);
  const defaultFolder = useApp((s) => s.defaultFolder);
  const [confirm, setConfirm] = useState<ConfirmRequest | null>(null);
  const computer = chat.workspace.scope === "computer";
  const folder = chat.workspace.folder;
  const label = folder === defaultFolder ? "Sandbox" : baseName(folder);

  const setScope = (scope: Scope) => {
    if (scope === "folder") return void configure(chat.id, { scope });
    setConfirm({
      title: "Give the model your whole computer?",
      description: (
        <>
          <p>It will be able to reach any file your Windows account can, not just the working folder. System folders stay protected.</p>
          <p className="mt-2">Your approval setting still applies, and local models can make mistakes. Keep "Ask first" unless you trust the task.</p>
        </>
      ),
      action: "Allow the whole computer",
      onConfirm: () => void configure(chat.id, { scope }),
    });
  };

  return (
    <>
      <DropdownMenu>
        <DropdownMenuTrigger asChild>
          <Button variant="ghost" size="sm" className={cn(chip, computer && "text-warning hover:text-warning")} title={folder}>
            {computer ? <Monitor /> : <Folder />}
            <span className="max-w-36 truncate">{computer ? "Whole computer" : label}</span>
          </Button>
        </DropdownMenuTrigger>
        <DropdownMenuContent align="start" side="top" className="w-80">
          <DropdownMenuLabel className="text-xs text-muted-foreground">Where the model can work</DropdownMenuLabel>
          <DropdownMenuRadioGroup value={chat.workspace.scope} onValueChange={(v) => setScope(v as Scope)}>
            {SCOPES.map((s) => (
              <DropdownMenuRadioItem key={s.value} value={s.value} className="items-start">
                <span>
                  <span className="block text-[13px]">{s.label}</span>
                  <span className="block text-xs text-muted-foreground">{s.description}</span>
                </span>
              </DropdownMenuRadioItem>
            ))}
          </DropdownMenuRadioGroup>
          <DropdownMenuSeparator />
          <DropdownMenuLabel className="selectable truncate text-xs font-normal text-muted-foreground" title={folder}>
            {folder}
          </DropdownMenuLabel>
          <DropdownMenuItem
            onSelect={() =>
              void pickFolder("Choose the working folder").then(async (picked) => {
                if (picked) await configure(chat.id, { folder: picked });
              })
            }
          >
            <FolderInput /> Choose another folder…
          </DropdownMenuItem>
          {folder !== defaultFolder && (
            <DropdownMenuItem onSelect={() => void configure(chat.id, { folder: defaultFolder })}>
              <RotateCcw /> Use the built-in sandbox
            </DropdownMenuItem>
          )}
          <DropdownMenuItem onSelect={() => void attempt(api.openFolder(chat.id))}>
            <ExternalLink /> Show in Explorer
          </DropdownMenuItem>
        </DropdownMenuContent>
      </DropdownMenu>
      <Confirm request={confirm} onClose={() => setConfirm(null)} />
    </>
  );
}

export function ApprovalMenu({ chat }: { chat: Conversation }) {
  const configure = useChat((s) => s.configure);
  const [confirm, setConfirm] = useState<ConfirmRequest | null>(null);
  const mode = APPROVAL_MODES.find((m) => m.value === chat.approval)!;
  const Icon = chat.approval === "full" ? ShieldAlert : chat.approval === "edits" ? ShieldCheck : Shield;

  const set = (approval: ApprovalMode) => {
    if (approval !== "full") return void configure(chat.id, { approval });
    setConfirm({
      title: "Let the model act without asking?",
      description:
        "It will edit and delete files, run commands and use websites without checking with you. A web page or file could trick it into doing something you didn't ask for. Use this only for work you can afford to lose.",
      action: "Turn on full access",
      destructive: true,
      onConfirm: () => void configure(chat.id, { approval }),
    });
  };

  return (
    <>
      <DropdownMenu>
        <DropdownMenuTrigger asChild>
          <Button variant="ghost" size="sm" className={cn(chip, chat.approval === "full" && "text-destructive hover:text-destructive")}>
            <Icon /> {mode.label}
          </Button>
        </DropdownMenuTrigger>
        <DropdownMenuContent align="start" side="top" className="w-80">
          <DropdownMenuLabel className="text-xs text-muted-foreground">When to ask you first</DropdownMenuLabel>
          <DropdownMenuRadioGroup value={chat.approval} onValueChange={(v) => set(v as ApprovalMode)}>
            {APPROVAL_MODES.map((m) => (
              <DropdownMenuRadioItem key={m.value} value={m.value} className="items-start">
                <span>
                  <span className="block text-[13px]">{m.label}</span>
                  <span className="block text-xs text-muted-foreground">{m.description}</span>
                </span>
              </DropdownMenuRadioItem>
            ))}
          </DropdownMenuRadioGroup>
        </DropdownMenuContent>
      </DropdownMenu>
      <Confirm request={confirm} onClose={() => setConfirm(null)} />
    </>
  );
}

const TOOL_ICONS = { files: FileCog, terminal: SquareTerminal, browser: Globe, skills: Sparkles };

export function ToolSwitches({ value, onChange }: { value: ToolToggles; onChange: (next: ToolToggles) => void }) {
  return (
    <div className="space-y-1">
      {TOOL_LABELS.map((tool) => {
        const Icon = TOOL_ICONS[tool.key];
        return (
          <label key={tool.key} className="flex cursor-pointer items-center gap-3 rounded-md p-2 hover:bg-accent/60">
            <Icon className="size-4 shrink-0 text-muted-foreground" />
            <span className="min-w-0 flex-1">
              <span className="block text-[13px] font-medium">{tool.label}</span>
              <span className="block text-xs text-muted-foreground">{tool.description}</span>
            </span>
            <Switch checked={value[tool.key]} onCheckedChange={(on) => onChange({ ...value, [tool.key]: on })} aria-label={tool.label} />
          </label>
        );
      })}
    </div>
  );
}

export function ToolsMenu({ chat }: { chat: Conversation }) {
  const configure = useChat((s) => s.configure);
  const on = Object.values(chat.tools).filter(Boolean).length;
  return (
    <Popover>
      <PopoverTrigger asChild>
        <Button variant="ghost" size="sm" className={chip}>
          <SlidersHorizontal /> Tools
          <span className="rounded bg-muted px-1.5 tabular-nums">{on}</span>
        </Button>
      </PopoverTrigger>
      <PopoverContent align="start" side="top" className="w-80 p-1.5">
        <ToolSwitches value={chat.tools} onChange={(tools) => void configure(chat.id, { tools })} />
      </PopoverContent>
    </Popover>
  );
}
