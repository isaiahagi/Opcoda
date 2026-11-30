import { toast } from "sonner";
import { create } from "zustand";
import { api, attempt, errorText } from "@/lib/api";
import { applyTheme } from "@/lib/theme";
import type { Bootstrap, Download, ModelRef, ProviderModels, Settings, Skill } from "@/lib/types";

export type View = "chat" | "models" | "settings";
export type ModelsTab = "installed" | "discover" | "huggingface" | "connections";
export type SettingsTab = "profile" | "appearance" | "instructions" | "skills" | "sandbox" | "browser" | "about";
export type PanelTab = "files" | "changes" | "browser";

interface AppState {
  ready: boolean;
  settings: Settings;
  skills: Skill[];
  downloads: Download[];
  keys: string[];
  totalMemoryBytes: number;
  version: string;
  defaultFolder: string;
  dataFolder: string;

  providers: ProviderModels[];
  scanning: boolean;
  scanned: boolean;

  view: View;
  modelsTab: ModelsTab;
  settingsTab: SettingsTab;
  sidebarOpen: boolean;
  panelOpen: boolean;
  panelTab: PanelTab;
  /** Bumped whenever the model's browser does something. */
  browserTick: number;

  load: (boot: Bootstrap) => void;
  scan: () => Promise<void>;
  /** Change settings immediately and save them. */
  update: (change: (draft: Settings) => void) => Promise<void>;
  setSkills: (skills: Skill[]) => void;
  setKeys: (keys: string[]) => void;
  upsertDownload: (download: Download) => void;
  dismissDownload: (id: string) => void;
  showModels: (tab?: ModelsTab) => void;
  showSettings: (tab?: SettingsTab) => void;
  showPanel: (tab: PanelTab) => void;
}

// Saves run one at a time so an older one can never overwrite a newer one.
let saving: Promise<unknown> = Promise.resolve();
let pendingSaves = 0;

export const useApp = create<AppState>((set, get) => ({
  ready: false,
  settings: null as unknown as Settings,
  skills: [],
  downloads: [],
  keys: [],
  totalMemoryBytes: 0,
  version: "",
  defaultFolder: "",
  dataFolder: "",
  providers: [],
  scanning: false,
  scanned: false,
  view: "chat",
  modelsTab: "installed",
  settingsTab: "profile",
  sidebarOpen: window.innerWidth >= 960,
  panelOpen: false,
  panelTab: "files",
  browserTick: 0,

  load: (boot) => {
    applyTheme(boot.settings.theme);
    set({
      ready: true,
      settings: boot.settings,
      skills: boot.skills,
      downloads: boot.downloads,
      keys: boot.keys,
      totalMemoryBytes: boot.totalMemoryBytes,
      version: boot.version,
      defaultFolder: boot.defaultFolder,
      dataFolder: boot.dataFolder,
    });
  },

  scan: async () => {
    if (get().scanning) return;
    set({ scanning: true });
    const providers = await attempt(api.scanProviders());
    set({ scanning: false, scanned: true, ...(providers ? { providers } : {}) });
  },

  update: async (change) => {
    const draft = structuredClone(get().settings);
    change(draft);
    set({ settings: draft });
    applyTheme(draft.theme);
    pendingSaves += 1;
    const run = saving.then(async () => {
      try {
        const saved = await api.saveSettings(draft);
        // Only adopt the cleaned-up copy if nothing newer is waiting.
        if (pendingSaves === 1) set({ settings: saved });
      } catch (error) {
        toast.error(errorText(error));
        const boot = await attempt(api.bootstrap());
        if (boot) set({ settings: boot.settings });
      } finally {
        pendingSaves -= 1;
      }
    });
    saving = run;
    await run;
  },

  setSkills: (skills) => set({ skills }),
  setKeys: (keys) => set({ keys }),

  upsertDownload: (download) => {
    const before = get().downloads.find((d) => d.id === download.id);
    set((s) => ({
      downloads: before ? s.downloads.map((d) => (d.id === download.id ? download : d)) : [download, ...s.downloads],
    }));
    if (before?.status === "downloading" && download.status === "completed") {
      toast.success(`${download.name} downloaded`);
      void get().scan();
    }
    if (before?.status === "downloading" && download.status === "failed") {
      toast.error(`${download.name}: ${download.message}`);
    }
  },

  dismissDownload: (id) => {
    void api.dismissDownload(id);
    set((s) => ({ downloads: s.downloads.filter((d) => d.id !== id) }));
  },

  showModels: (tab) => set((s) => ({ view: "models", modelsTab: tab ?? s.modelsTab })),
  showSettings: (tab) => set((s) => ({ view: "settings", settingsTab: tab ?? s.settingsTab })),
  showPanel: (tab) => set({ panelOpen: true, panelTab: tab }),
}));

/** The model a chat will use, if its server currently offers it. */
export function findModel(providers: ProviderModels[], ref: ModelRef | null | undefined) {
  if (!ref) return undefined;
  return providers.find((p) => p.status.providerId === ref.providerId)?.models.find((m) => m.id === ref.model);
}
