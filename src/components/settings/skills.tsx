import { FileUp, Pencil, Plus, Sparkles, Trash2 } from "lucide-react";
import { useState } from "react";
import { toast } from "sonner";
import { Confirm, type ConfirmRequest, Empty, IconButton } from "@/components/shared";
import { Button } from "@/components/ui/button";
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from "@/components/ui/dialog";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { Switch } from "@/components/ui/switch";
import { Textarea } from "@/components/ui/textarea";
import { api, attempt, errorText, pickFile } from "@/lib/api";
import type { Skill } from "@/lib/types";
import { cn } from "@/lib/utils";
import { useApp } from "@/store/app";

const BLANK: Skill = { id: "", name: "", description: "", instructions: "", enabled: true };

function Editor({ skill, onClose }: { skill: Skill; onClose: () => void }) {
  const [draft, setDraft] = useState(skill);
  const [error, setError] = useState<string | null>(null);
  const [saving, setSaving] = useState(false);
  const set = (patch: Partial<Skill>) => {
    setError(null);
    setDraft((d) => ({ ...d, ...patch }));
  };
  const dirty = JSON.stringify(draft) !== JSON.stringify(skill);

  return (
    <Dialog open onOpenChange={(open) => !open && onClose()}>
      <DialogContent
        className="flex max-h-[90vh] flex-col sm:max-w-2xl"
        // Don't lose typing to a stray click outside.
        onInteractOutside={(e) => dirty && e.preventDefault()}
      >
        <form
          className="contents"
          onSubmit={(e) => {
            e.preventDefault();
            setSaving(true);
            api.saveSkill(draft).then(
              (skills) => {
                useApp.getState().setSkills(skills);
                toast.success("Skill saved");
                onClose();
              },
              (err) => {
                setError(errorText(err));
                setSaving(false);
              },
            );
          }}
        >
          <DialogHeader>
            <DialogTitle>{skill.id ? "Edit skill" : "New skill"}</DialogTitle>
            <DialogDescription>
              Models see the name and description, and load the instructions when a task matches. You can also type /name in a message.
            </DialogDescription>
          </DialogHeader>
          <div className="min-h-0 flex-1 space-y-3 overflow-y-auto px-0.5">
            <div className="space-y-1.5">
              <Label htmlFor="skill-name">Name</Label>
              <Input
                id="skill-name"
                autoFocus
                value={draft.name}
                onChange={(e) => set({ name: e.target.value.toLowerCase().replace(/[^a-z0-9-]+/g, "-").replace(/^-/, "") })}
                placeholder="release-notes"
                maxLength={48}
                className="font-mono"
                spellCheck={false}
              />
            </div>
            <div className="space-y-1.5">
              <Label htmlFor="skill-description">When to use it</Label>
              <Input
                id="skill-description"
                value={draft.description}
                onChange={(e) => set({ description: e.target.value })}
                placeholder="Write release notes from recent changes."
                maxLength={300}
              />
            </div>
            <div className="space-y-1.5">
              <Label htmlFor="skill-instructions">Instructions</Label>
              <Textarea
                id="skill-instructions"
                value={draft.instructions}
                onChange={(e) => set({ instructions: e.target.value })}
                placeholder={"1. Read CHANGELOG.md.\n2. Group changes into Added, Fixed and Changed.\n3. Keep each line short."}
                className="field-sizing-fixed min-h-64 font-mono text-[13px] leading-relaxed"
                maxLength={40000}
              />
            </div>
          </div>
          {error && <p className="selectable text-sm text-destructive">{error}</p>}
          <DialogFooter>
            <Button type="button" variant="outline" onClick={onClose}>
              Cancel
            </Button>
            <Button type="submit" disabled={saving || !draft.name || !draft.description.trim() || !draft.instructions.trim()}>
              Save skill
            </Button>
          </DialogFooter>
        </form>
      </DialogContent>
    </Dialog>
  );
}

export function Skills() {
  const skills = useApp((s) => s.skills);
  const setSkills = useApp((s) => s.setSkills);
  const [editing, setEditing] = useState<Skill | null>(null);
  const [confirm, setConfirm] = useState<ConfirmRequest | null>(null);

  const importSkill = async () => {
    const path = await pickFile("Skill file (Markdown)", ["md", "txt"]);
    if (!path) return;
    const next = await attempt(api.importSkill(path));
    if (next) {
      setSkills(next);
      toast.success("Skill imported. Read it over before relying on it.");
    }
  };

  return (
    <div className="space-y-3">
      <div className="flex gap-2">
        <Button size="sm" onClick={() => setEditing(BLANK)}>
          <Plus /> New skill
        </Button>
        <Button size="sm" variant="outline" onClick={() => void importSkill()}>
          <FileUp /> Import SKILL.md
        </Button>
      </div>
      {skills.length ? (
        <ul className="divide-y rounded-xl border bg-card">
          {skills.map((skill) => (
            <li key={skill.id} className="flex items-center gap-3 p-3.5">
              <Sparkles className={cn("size-4 shrink-0", skill.enabled ? "text-brand" : "text-muted-foreground")} />
              <button type="button" className="min-w-0 flex-1 text-left" onClick={() => setEditing(skill)}>
                <span className="block truncate font-mono text-[13px] font-medium">/{skill.name}</span>
                <span className="block truncate text-[13px] text-muted-foreground">{skill.description}</span>
              </button>
              <IconButton label={`Edit ${skill.name}`} onClick={() => setEditing(skill)}>
                <Pencil />
              </IconButton>
              <IconButton
                label={`Delete ${skill.name}`}
                className="hover:text-destructive"
                onClick={() =>
                  setConfirm({
                    title: `Delete /${skill.name}?`,
                    description: "This can't be undone.",
                    action: "Delete skill",
                    destructive: true,
                    onConfirm: () => void attempt(api.deleteSkill(skill.id)).then((next) => next && setSkills(next)),
                  })
                }
              >
                <Trash2 />
              </IconButton>
              <Switch
                checked={skill.enabled}
                aria-label={`Use ${skill.name}`}
                onCheckedChange={(enabled) => void attempt(api.saveSkill({ ...skill, enabled })).then((next) => next && setSkills(next))}
              />
            </li>
          ))}
        </ul>
      ) : (
        <Empty icon={<Sparkles />} title="No skills yet" className="rounded-xl border border-dashed">
          Create one for any task you explain more than once.
        </Empty>
      )}
      {editing && <Editor skill={editing} onClose={() => setEditing(null)} />}
      <Confirm request={confirm} onClose={() => setConfirm(null)} />
    </div>
  );
}
