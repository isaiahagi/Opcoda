import { FolderSearch, Power, RotateCcw } from "lucide-react";
import { toast } from "sonner";
import { Button } from "@/components/ui/button";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import { Switch } from "@/components/ui/switch";
import { api, attempt, pickFile } from "@/lib/api";
import type { SearchEngine } from "@/lib/types";
import { useApp } from "@/store/app";
import { Group, Row } from "./layout";

const ENGINES: { value: SearchEngine; label: string }[] = [
  { value: "duckduckgo", label: "DuckDuckGo" },
  { value: "bing", label: "Bing" },
  { value: "google", label: "Google" },
  { value: "brave", label: "Brave Search" },
];

export function BrowserSection() {
  const browser = useApp((s) => s.settings.browser);
  const update = useApp((s) => s.update);
  return (
    <div className="space-y-5">
      <Group>
        <Row title="Run in the background" description="Watch it in the Browser panel. Turn off to get a real window you can use too.">
          <Switch
            checked={browser.headless}
            aria-label="Run in the background"
            onCheckedChange={(on) => void update((s) => void (s.browser.headless = on))}
          />
        </Row>
        <Row title="Search engine" description="Used when the model searches the web.">
          <Select value={browser.searchEngine} onValueChange={(v: SearchEngine) => void update((s) => void (s.browser.searchEngine = v))}>
            <SelectTrigger className="w-44" aria-label="Search engine">
              <SelectValue />
            </SelectTrigger>
            <SelectContent>
              {ENGINES.map((e) => (
                <SelectItem key={e.value} value={e.value}>
                  {e.label}
                </SelectItem>
              ))}
            </SelectContent>
          </Select>
        </Row>
        <Row
          title="Browser program"
          description={<span className="selectable break-all">{browser.executable || "Found automatically: Edge, Chrome or Brave"}</span>}
        >
          <Button
            size="sm"
            variant="outline"
            onClick={() =>
              void pickFile("Chromium browser", ["exe"]).then(async (p) => {
                if (p) await update((s) => void (s.browser.executable = p));
              })
            }
          >
            <FolderSearch /> Choose
          </Button>
          {browser.executable && (
            <Button size="sm" variant="ghost" onClick={() => void update((s) => void (s.browser.executable = ""))}>
              <RotateCcw /> Automatic
            </Button>
          )}
        </Row>
        <Row title="Close the browser" description="It reopens the next time it's needed.">
          <Button size="sm" variant="outline" onClick={() => void attempt(api.browserClose()).then(() => toast.success("Browser closed"))}>
            <Power /> Close
          </Button>
        </Row>
      </Group>
      <p className="text-[13px] leading-relaxed text-muted-foreground">
        The model's browser uses its own profile, so it doesn't have your sign-ins, history or passwords. It can't download files, and
        Opcoda won't let a model type into password fields. If you sign in to a site in it yourself, the model can use that session. Unless a
        chat has full access, only websites you approved load, including after redirects. HTML files from your computer are previewed without
        network access.
      </p>
    </div>
  );
}
