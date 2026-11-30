import { Download, FolderTree, Globe, LayoutTemplate, LoaderCircle, Play, Wand2 } from "lucide-react";
import { useState } from "react";
import { Logo } from "@/components/logo";
import { Button } from "@/components/ui/button";
import { api, attempt } from "@/lib/api";
import { greeting } from "@/lib/format";
import { useApp } from "@/store/app";
import { useChat } from "@/store/chat";

const SUGGESTIONS = [
  { icon: FolderTree, title: "Explore this folder", prompt: "Look through the working folder and tell me what's in it." },
  { icon: LayoutTemplate, title: "Build a web page", prompt: "/web-page Make a landing page for a neighborhood coffee shop, then open it in your browser." },
  { icon: Globe, title: "Research something", prompt: "/web-research What are good habits for keeping a Windows PC fast?" },
  { icon: Wand2, title: "Tidy up files", prompt: "/tidy-folder Suggest how to organize the files here before moving anything." },
];

/** Shown when no model server has a model ready. */
function Setup() {
  const providers = useApp((s) => s.providers);
  const configs = useApp((s) => s.settings.providers);
  const [starting, setStarting] = useState<string | null>(null);
  const startable = providers.filter((p) => p.status.canStart);

  const start = async (id: string) => {
    setStarting(id);
    await attempt(api.startRuntime(id));
    await useApp.getState().scan();
    setStarting(null);
  };

  return (
    <div className="w-full max-w-xl rounded-xl border bg-card p-4 text-left">
      <p className="text-sm font-medium">Connect a model to get started</p>
      <p className="mt-1 text-[13px] leading-relaxed text-muted-foreground">
        {startable.length
          ? "A model app is installed but isn't running."
          : "Opcoda works with Ollama, LM Studio and Unsloth Studio, or any OpenAI compatible server."}
      </p>
      <div className="mt-3 flex flex-wrap gap-2">
        {startable.map((p) => {
          const name = configs.find((c) => c.id === p.status.providerId)?.name ?? p.status.providerId;
          return (
            <Button key={p.status.providerId} size="sm" disabled={starting !== null} onClick={() => void start(p.status.providerId)}>
              {starting === p.status.providerId ? <LoaderCircle className="animate-spin" /> : <Play />} Start {name}
            </Button>
          );
        })}
        <Button size="sm" variant="outline" onClick={() => useApp.getState().showModels("discover")}>
          <Download /> Download a model
        </Button>
        <Button size="sm" variant="ghost" onClick={() => useApp.getState().showModels("connections")}>
          Set up connections
        </Button>
      </div>
    </div>
  );
}

export function Welcome({ chatId }: { chatId: string }) {
  const name = useApp((s) => s.settings.profile.name);
  const skills = useApp((s) => s.skills);
  const ready = useApp((s) => s.providers.some((p) => p.models.length > 0));
  const scanned = useApp((s) => s.scanned);

  return (
    <div className="flex min-h-0 flex-1 flex-col overflow-y-auto">
      <div className="m-auto flex w-full max-w-3xl flex-col items-center gap-6 px-6 py-8 text-center">
        <Logo className="size-14" />
        <div>
          <h2 className="text-2xl font-semibold tracking-tight text-balance">
            {greeting()}
            {name ? `, ${name.split(" ")[0]}` : ""}
          </h2>
          <p className="mt-1.5 text-[15px] text-muted-foreground">Your local model, with its own files and browser.</p>
        </div>
        {scanned && !ready && <Setup />}
        <div className="grid w-full max-w-xl grid-cols-1 gap-2 sm:grid-cols-2">
          {SUGGESTIONS.map((s) => (
            <button
              type="button"
              key={s.title}
              onClick={() => {
                // Drop a slash command if that skill no longer exists.
                const command = /^\/([\w-]+)\s+/.exec(s.prompt);
                const known = !command || skills.some((k) => k.enabled && k.name === command[1]);
                useChat.getState().setDraft(chatId, known ? s.prompt : s.prompt.slice(command![0].length));
                document.querySelector<HTMLTextAreaElement>("textarea[aria-label=Message]")?.focus();
              }}
              className="flex items-start gap-3 rounded-xl border bg-card/50 p-3.5 text-left transition-colors hover:border-ring/50 hover:bg-card"
            >
              <s.icon className="mt-0.5 size-4 shrink-0 text-brand" />
              <span>
                <span className="block text-[13px] font-medium">{s.title}</span>
                <span className="line-clamp-2 text-xs leading-relaxed text-muted-foreground">{s.prompt.replace(/^\/[\w-]+\s+/, "")}</span>
              </span>
            </button>
          ))}
        </div>
      </div>
    </div>
  );
}
