import { cn } from "@/lib/utils";

/** The coda sign: a ring crossed by two strokes. */
export function Mark({ className }: { className?: string }) {
  return (
    <svg viewBox="0 0 24 24" className={cn("size-4", className)} fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" aria-hidden>
      <ellipse cx="12" cy="12" rx="5.6" ry="6.6" />
      <path d="M12 2.5v19M2.5 12h19" />
    </svg>
  );
}

export function Logo({ className }: { className?: string }) {
  return (
    <span
      className={cn(
        "grid shrink-0 place-items-center rounded-[28%] bg-gradient-to-b from-[#2a261f] to-[#121110] text-[#efc27b] shadow-sm ring-1 ring-white/10",
        className ?? "size-8",
      )}
    >
      <Mark className="size-[68%]" />
    </span>
  );
}
