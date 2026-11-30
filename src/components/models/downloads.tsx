import { CircleAlert, CircleCheck, X } from "lucide-react";
import { IconButton } from "@/components/shared";
import { Progress } from "@/components/ui/progress";
import { api, attempt } from "@/lib/api";
import { formatBytes } from "@/lib/format";
import type { Download } from "@/lib/types";
import { useApp } from "@/store/app";

function Row({ download }: { download: Download }) {
  const active = download.status === "downloading";
  const percent = download.total ? Math.min(100, (download.completed / download.total) * 100) : 0;
  return (
    <li className="rounded-xl border bg-card p-3">
      <div className="flex items-center gap-2.5">
        {download.status === "completed" && <CircleCheck className="size-4 shrink-0 text-success" />}
        {download.status === "failed" && <CircleAlert className="size-4 shrink-0 text-destructive" />}
        <div className="min-w-0 flex-1">
          <p className="truncate text-[13px] font-medium" title={download.name}>
            {download.name}
          </p>
          <p className="selectable text-xs text-muted-foreground" title={download.destination ?? undefined}>
            {download.message}
            {active && download.total > 0 && ` · ${formatBytes(download.completed)} of ${formatBytes(download.total)}`}
            {active && download.bytesPerSecond > 0 && ` · ${formatBytes(download.bytesPerSecond)}/s`}
          </p>
        </div>
        {active && <span className="text-xs tabular-nums text-muted-foreground">{Math.floor(percent)}%</span>}
        <IconButton
          label={active ? "Cancel download" : "Dismiss"}
          onClick={() => (active ? void attempt(api.cancelDownload(download.id)) : useApp.getState().dismissDownload(download.id))}
        >
          <X />
        </IconButton>
      </div>
      {active && <Progress value={percent} className="mt-2.5 h-1.5" />}
    </li>
  );
}

export function Downloads() {
  const downloads = useApp((s) => s.downloads);
  if (!downloads.length) return null;
  return (
    <section aria-label="Downloads" className="mb-6">
      <h2 className="mb-2 text-xs font-medium text-muted-foreground">Downloads</h2>
      <ul className="space-y-2">
        {downloads.map((d) => (
          <Row key={d.id} download={d} />
        ))}
      </ul>
    </section>
  );
}
