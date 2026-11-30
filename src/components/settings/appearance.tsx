import { Check } from "lucide-react";
import type { Theme } from "@/lib/types";
import { cn } from "@/lib/utils";
import { useApp } from "@/store/app";

const THEMES: { value: Theme; label: string }[] = [
  { value: "light", label: "Light" },
  { value: "dark", label: "Dark" },
  { value: "system", label: "Match Windows" },
];

/** A tiny drawing of the app in one theme. */
function Mock({ dark }: { dark: boolean }) {
  return (
    <div className={cn("flex h-full w-full gap-1.5 p-2", dark ? "bg-[#0f0e0d]" : "bg-[#f3f1ed]")}>
      <div className="flex w-1/4 flex-col gap-1">
        <span className="h-2 w-3/4 rounded-full bg-[#d9a45a]" />
        <span className={cn("mt-1 h-1.5 rounded-full", dark ? "bg-white/20" : "bg-black/15")} />
        <span className={cn("h-1.5 w-2/3 rounded-full", dark ? "bg-white/12" : "bg-black/10")} />
      </div>
      <div className={cn("flex flex-1 flex-col justify-end gap-1 rounded-md border p-2", dark ? "border-white/10 bg-[#171614]" : "border-black/8 bg-white")}>
        <span className={cn("ml-auto h-2.5 w-1/2 rounded-full", dark ? "bg-white/14" : "bg-black/8")} />
        <span className={cn("h-1.5 w-4/5 rounded-full", dark ? "bg-white/25" : "bg-black/20")} />
        <span className={cn("h-1.5 w-3/5 rounded-full", dark ? "bg-white/25" : "bg-black/20")} />
        <span className={cn("mt-1 h-4 rounded-md border", dark ? "border-white/12" : "border-black/12")} />
      </div>
    </div>
  );
}

export function ThemePicker() {
  const theme = useApp((s) => s.settings.theme);
  const update = useApp((s) => s.update);
  return (
    <div role="radiogroup" aria-label="Theme" className="grid grid-cols-3 gap-3">
      {THEMES.map((t) => (
        <button
          type="button"
          role="radio"
          aria-checked={theme === t.value}
          key={t.value}
          onClick={() => void update((s) => void (s.theme = t.value))}
          className={cn(
            "overflow-hidden rounded-xl border bg-card text-left transition-all hover:border-ring/50",
            theme === t.value && "border-ring ring-2 ring-ring/40",
          )}
        >
          <div className="relative h-24">
            {t.value === "system" ? (
              <>
                <Mock dark={false} />
                <div className="absolute inset-0 [clip-path:polygon(100%_0,100%_100%,0_100%)]">
                  <Mock dark />
                </div>
              </>
            ) : (
              <Mock dark={t.value === "dark"} />
            )}
          </div>
          <span className="flex items-center justify-between border-t px-3 py-2 text-[13px] font-medium">
            {t.label}
            {theme === t.value && <Check className="size-3.5 text-brand" />}
          </span>
        </button>
      ))}
    </div>
  );
}

export function Appearance() {
  return <ThemePicker />;
}
