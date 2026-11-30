import { ImagePlus, Trash2 } from "lucide-react";
import { useRef } from "react";
import { toast } from "sonner";
import { useDraft } from "@/components/shared";
import { UserAvatar } from "@/components/user-avatar";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { Textarea } from "@/components/ui/textarea";
import { resizeAvatar } from "@/lib/image";
import { useApp } from "@/store/app";
import { Group, Row, Stack } from "./layout";

export function Profile() {
  const profile = useApp((s) => s.settings.profile);
  const update = useApp((s) => s.update);
  const picker = useRef<HTMLInputElement>(null);
  const name = useDraft(profile.name, (v) => void update((s) => void (s.profile.name = v)));
  const about = useDraft(profile.about, (v) => void update((s) => void (s.profile.about = v)));

  const choose = async (file: File | undefined) => {
    if (!file) return;
    try {
      const avatar = await resizeAvatar(file);
      await update((s) => void (s.profile.avatar = avatar));
    } catch {
      toast.error("That image couldn't be read. Try a PNG or JPEG.");
    }
  };

  return (
    <Group>
      <Row title="Picture" description="Shown in the sidebar. It stays on this computer.">
        <UserAvatar className="size-14 text-base" />
        <input
          ref={picker}
          type="file"
          accept="image/png,image/jpeg,image/webp,image/gif"
          className="hidden"
          onChange={(e) => {
            void choose(e.target.files?.[0]);
            e.target.value = "";
          }}
        />
        <Button variant="outline" size="sm" onClick={() => picker.current?.click()}>
          <ImagePlus /> {profile.avatar ? "Change" : "Upload"}
        </Button>
        {profile.avatar && (
          <Button variant="ghost" size="icon-sm" aria-label="Remove picture" onClick={() => void update((s) => void (s.profile.avatar = null))}>
            <Trash2 />
          </Button>
        )}
      </Row>
      <Row title="Name" description="Models are told your name." htmlFor="profile-name">
        <Input id="profile-name" {...name} maxLength={60} placeholder="Your name" className="w-56" />
      </Row>
      <Stack title="About you" description="Anything models should keep in mind: your work, your skill level, how you like answers." htmlFor="profile-about">
        <Textarea
          id="profile-about"
          {...about}
          rows={5}
          maxLength={4000}
          placeholder="I'm learning web development. Explain things simply and keep code short."
        />
      </Stack>
    </Group>
  );
}
