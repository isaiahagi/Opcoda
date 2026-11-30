import { ExternalLink } from "lucide-react";
import { Logo } from "@/components/logo";
import { Button } from "@/components/ui/button";
import { openExternal } from "@/lib/api";
import { useApp } from "@/store/app";
import { Group, Row } from "./layout";

const REPOSITORY = "https://github.com/isaiahagi/Opcoda";

export function About() {
  const version = useApp((s) => s.version);
  const dataFolder = useApp((s) => s.dataFolder);
  return (
    <div className="space-y-5">
      <div className="flex items-center gap-4">
        <Logo className="size-14" />
        <div>
          <p className="text-base font-semibold">Opcoda</p>
          <p className="selectable text-sm text-muted-foreground">Version {version}</p>
        </div>
      </div>
      <Group>
        <Row title="Your data" description={<span className="selectable break-all">{dataFolder}</span>}>
          <span className="text-xs text-muted-foreground">Stored only on this PC</span>
        </Row>
        <Row title="Source and releases" description="Report problems or get the latest version.">
          <Button size="sm" variant="outline" onClick={() => openExternal(REPOSITORY)}>
            <ExternalLink /> GitHub
          </Button>
        </Row>
        <Row title="Keyboard shortcuts" description="Ctrl+N new chat · Ctrl+B sidebar · Ctrl+, settings · Esc stop">
          <span />
        </Row>
      </Group>
      <p className="text-[13px] leading-relaxed text-muted-foreground">
        Opcoda sends nothing about you to its authors. It connects to your model servers, to Hugging Face and Ollama when you search for
        or download models, and to whatever websites the browser visits.
      </p>
    </div>
  );
}
