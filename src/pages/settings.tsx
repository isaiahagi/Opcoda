import { AppWindow, BookText, Globe, Info, Palette, ShieldCheck, Sparkles, UserRound } from "lucide-react";
import type { ComponentType } from "react";
import { About } from "@/components/settings/about";
import { Appearance } from "@/components/settings/appearance";
import { BrowserSection } from "@/components/settings/browser";
import { Instructions } from "@/components/settings/instructions";
import { Profile } from "@/components/settings/profile";
import { SandboxSection } from "@/components/settings/sandbox";
import { Skills } from "@/components/settings/skills";
import { PageHeader } from "@/components/shared";
import { cn } from "@/lib/utils";
import { type SettingsTab, useApp } from "@/store/app";

const SECTIONS: { id: SettingsTab; label: string; description: string; icon: ComponentType; body: ComponentType }[] = [
  { id: "profile", label: "Profile", description: "How you appear, and what your models know about you.", icon: UserRound, body: Profile },
  { id: "appearance", label: "Appearance", description: "Light, dark, or whatever Windows is using.", icon: Palette, body: Appearance },
  { id: "instructions", label: "Model instructions", description: "Standing instructions and generation settings.", icon: BookText, body: Instructions },
  { id: "skills", label: "Custom skills", description: "Reusable instructions a model loads when a task calls for them.", icon: Sparkles, body: Skills },
  { id: "sandbox", label: "Sandbox", description: "Defaults for what new chats can touch.", icon: ShieldCheck, body: SandboxSection },
  { id: "browser", label: "Browser", description: "The model's own browser.", icon: Globe, body: BrowserSection },
  { id: "about", label: "About", description: "Version and where your data lives.", icon: Info, body: About },
];

export function SettingsPage() {
  const tab = useApp((s) => s.settingsTab);
  const section = SECTIONS.find((s) => s.id === tab) ?? SECTIONS[0];
  const Body = section.body;
  return (
    <div className="flex min-w-0 flex-1 flex-col">
      <PageHeader
        title={
          <span className="flex items-center gap-2">
            <AppWindow className="size-4 text-muted-foreground" /> Settings
          </span>
        }
      />
      <div className="flex min-h-0 flex-1 flex-col md:flex-row">
        <nav
          aria-label="Settings sections"
          className="flex shrink-0 gap-0.5 overflow-x-auto border-b p-2 md:w-52 md:flex-col md:border-r md:border-b-0 md:p-3"
        >
          {SECTIONS.map(({ id, label, icon: Icon }) => (
            <button
              type="button"
              key={id}
              aria-current={id === section.id ? "page" : undefined}
              onClick={() => useApp.setState({ settingsTab: id })}
              className={cn(
                "flex h-8 shrink-0 items-center gap-2.5 rounded-md px-2.5 text-[13px] text-muted-foreground transition-colors hover:bg-accent hover:text-foreground [&_svg]:size-4",
                id === section.id && "bg-accent font-medium text-foreground",
              )}
            >
              <Icon />
              {label}
            </button>
          ))}
        </nav>
        <div key={section.id} className="min-h-0 flex-1 overflow-y-auto">
          <div className="mx-auto w-full max-w-2xl px-6 py-7">
            <h2 className="text-xl font-semibold tracking-tight">{section.label}</h2>
            <p className="mt-1 mb-6 text-sm text-muted-foreground">{section.description}</p>
            <Body />
          </div>
        </div>
      </div>
    </div>
  );
}
