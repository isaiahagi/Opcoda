import { User } from "lucide-react";
import { cn } from "@/lib/utils";
import { useApp } from "@/store/app";

export function UserAvatar({ className }: { className?: string }) {
  const { avatar, name } = useApp((s) => s.settings.profile);
  const initials = name
    .split(/\s+/)
    .filter(Boolean)
    .slice(0, 2)
    .map((part) => part[0]?.toUpperCase())
    .join("");
  return (
    <span
      className={cn(
        "grid shrink-0 place-items-center overflow-hidden rounded-full bg-brand-soft text-xs font-semibold text-brand ring-1 ring-border",
        className,
      )}
    >
      {avatar ? (
        <img src={avatar} alt="" className="size-full object-cover" draggable={false} />
      ) : initials ? (
        initials
      ) : (
        <User className="size-1/2" />
      )}
    </span>
  );
}
