import { type ReactNode, useEffect, useRef, useState } from "react";
import { PanelLeft } from "lucide-react";
import { Button } from "@/components/ui/button";
import { Tooltip, TooltipContent, TooltipTrigger } from "@/components/ui/tooltip";
import {
  AlertDialog,
  AlertDialogAction,
  AlertDialogCancel,
  AlertDialogContent,
  AlertDialogDescription,
  AlertDialogFooter,
  AlertDialogHeader,
  AlertDialogTitle,
} from "@/components/ui/alert-dialog";
import { cn } from "@/lib/utils";
import { useApp } from "@/store/app";

export function Hint({ label, children, side }: { label: ReactNode; children: ReactNode; side?: "top" | "bottom" | "left" | "right" }) {
  return (
    <Tooltip>
      <TooltipTrigger asChild>{children}</TooltipTrigger>
      <TooltipContent side={side}>{label}</TooltipContent>
    </Tooltip>
  );
}

export function IconButton({ label, className, ...props }: React.ComponentProps<typeof Button> & { label: string }) {
  return (
    <Hint label={label}>
      <Button variant="ghost" size="icon-sm" aria-label={label} className={cn("text-muted-foreground", className)} {...props} />
    </Hint>
  );
}

export function SidebarToggle() {
  return (
    <IconButton label="Toggle sidebar (Ctrl+B)" onClick={() => useApp.setState((s) => ({ sidebarOpen: !s.sidebarOpen }))}>
      <PanelLeft />
    </IconButton>
  );
}

export function PageHeader({ title, children }: { title: ReactNode; children?: ReactNode }) {
  return (
    <header className="flex h-13 shrink-0 items-center gap-2 border-b px-3">
      <SidebarToggle />
      <div className="h-4 w-px bg-border" />
      <h1 className="min-w-0 flex-1 truncate px-1 text-sm font-medium">{title}</h1>
      {children}
    </header>
  );
}

export function Empty({ icon, title, children, className }: { icon?: ReactNode; title: string; children?: ReactNode; className?: string }) {
  return (
    <div className={cn("flex flex-col items-center gap-2 px-6 py-10 text-center", className)}>
      {icon && <div className="mb-1 text-muted-foreground [&_svg]:size-6">{icon}</div>}
      <p className="text-sm font-medium">{title}</p>
      {children && <div className="max-w-sm text-[13px] leading-relaxed text-muted-foreground">{children}</div>}
    </div>
  );
}

export interface ConfirmRequest {
  title: string;
  description: ReactNode;
  action: string;
  destructive?: boolean;
  onConfirm: () => void;
}

export function Confirm({ request, onClose }: { request: ConfirmRequest | null; onClose: () => void }) {
  // Keep the text in place while the dialog animates closed.
  const [shown, setShown] = useState(request);
  useEffect(() => {
    if (request) setShown(request);
  }, [request]);
  return (
    <AlertDialog open={request !== null} onOpenChange={(open) => !open && onClose()}>
      <AlertDialogContent>
        <AlertDialogHeader>
          <AlertDialogTitle>{shown?.title}</AlertDialogTitle>
          <AlertDialogDescription asChild>
            <div className="text-sm leading-relaxed text-muted-foreground">{shown?.description}</div>
          </AlertDialogDescription>
        </AlertDialogHeader>
        <AlertDialogFooter>
          <AlertDialogCancel>Cancel</AlertDialogCancel>
          <AlertDialogAction
            variant={shown?.destructive ? "destructive" : "default"}
            onClick={() => shown?.onConfirm()}
          >
            {shown?.action}
          </AlertDialogAction>
        </AlertDialogFooter>
      </AlertDialogContent>
    </AlertDialog>
  );
}

/** A text value that saves itself shortly after typing stops, and when it loses focus. */
export function useDraft(value: string, save: (next: string) => void, delay = 700) {
  const [draft, setDraft] = useState(value);
  const state = useRef({ draft: value, saved: value, save, timer: 0 });
  state.current.save = save;

  useEffect(() => {
    // Adopt outside changes only when there is nothing unsaved here.
    if (state.current.draft === state.current.saved) {
      state.current.draft = value;
      setDraft(value);
    }
    state.current.saved = value;
  }, [value]);

  const commit = useRef(() => {
    const s = state.current;
    window.clearTimeout(s.timer);
    if (s.draft !== s.saved) {
      s.saved = s.draft;
      s.save(s.draft);
    }
  }).current;

  useEffect(() => () => commit(), [commit]);

  return {
    value: draft,
    onChange: (event: { target: { value: string } }) => {
      const next = event.target.value;
      setDraft(next);
      state.current.draft = next;
      window.clearTimeout(state.current.timer);
      state.current.timer = window.setTimeout(commit, delay);
    },
    onBlur: commit,
  };
}
