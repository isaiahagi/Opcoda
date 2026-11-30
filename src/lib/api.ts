import { invoke } from "@tauri-apps/api/core";
import { open } from "@tauri-apps/plugin-dialog";
import { openUrl } from "@tauri-apps/plugin-opener";
import { toast } from "sonner";
import type {
  Bootstrap,
  BrowserInput,
  BrowserView,
  ChatConfig,
  Conversation,
  Decision,
  Download,
  FileEntry,
  FilePreview,
  HfFile,
  HfModel,
  HfVariant,
  ProviderModels,
  Settings,
  Skill,
  Summary,
} from "./types";

export const api = {
  bootstrap: () => invoke<Bootstrap>("bootstrap"),
  saveSettings: (settings: Settings) => invoke<Settings>("save_settings", { settings }),
  setApiKey: (providerId: string, key: string) => invoke<string[]>("set_api_key", { providerId, key }),

  scanProviders: () => invoke<ProviderModels[]>("scan_providers"),
  startRuntime: (providerId: string) => invoke<void>("start_runtime", { providerId }),
  deleteModel: (providerId: string, model: string) => invoke<void>("delete_model", { providerId, model }),

  downloadOllama: (model: string) => invoke<Download>("download_ollama", { model }),
  downloadLmStudio: (model: string) => invoke<Download>("download_lmstudio", { model }),
  downloadFiles: (
    repo: string,
    name: string,
    files: HfFile[],
    destination: { to: "lmStudio" } | { to: "folder"; path: string },
  ) => invoke<Download>("download_files", { repo, name, files, destination }),
  cancelDownload: (id: string) => invoke<void>("cancel_download", { id }),
  dismissDownload: (id: string) => invoke<void>("dismiss_download", { id }),
  searchModels: (query: string) => invoke<HfModel[]>("search_models", { query }),
  modelFiles: (repo: string) => invoke<HfVariant[]>("model_files", { repo }),

  getConversation: (id: string) => invoke<Conversation>("get_conversation", { id }),
  createConversation: () => invoke<Conversation>("create_conversation"),
  deleteConversation: (id: string) => invoke<void>("delete_conversation", { id }),
  renameConversation: (id: string, title: string) => invoke<Summary>("rename_conversation", { id, title }),
  configureConversation: (id: string, config: ChatConfig) =>
    invoke<Conversation>("configure_conversation", { id, config }),
  sendMessage: (id: string, text: string) => invoke<void>("send_message", { id, text }),
  retryMessage: (id: string) => invoke<void>("retry_message", { id }),
  stopRun: (id: string) => invoke<void>("stop_run", { id }),
  resolveApproval: (requestId: string, decision: Decision) =>
    invoke<boolean>("resolve_approval", { requestId, decision }),

  listFiles: (id: string, path: string) => invoke<FileEntry[]>("list_files", { id, path }),
  previewFile: (id: string, path: string) => invoke<FilePreview>("preview_file", { id, path }),
  undoChange: (id: string, changeId: string) => invoke<Conversation>("undo_change", { id, changeId }),
  openFolder: (id: string) => invoke<void>("open_folder", { id }),

  saveSkill: (skill: Skill) => invoke<Skill[]>("save_skill", { skill }),
  deleteSkill: (id: string) => invoke<Skill[]>("delete_skill", { id }),
  importSkill: (path: string) => invoke<Skill[]>("import_skill", { path }),

  browserView: () => invoke<BrowserView | null>("browser_view"),
  browserOpen: (address: string) => invoke<void>("browser_open", { address }),
  browserInput: (input: BrowserInput) => invoke<void>("browser_input", { input }),
  browserClose: () => invoke<void>("browser_close"),
};

export function errorText(error: unknown): string {
  return typeof error === "string" ? error : error instanceof Error ? error.message : JSON.stringify(error);
}

/** Run an action and show any failure as a toast. Returns undefined when it failed. */
export async function attempt<T>(action: Promise<T>): Promise<T | undefined> {
  try {
    return await action;
  } catch (error) {
    toast.error(errorText(error));
    return undefined;
  }
}

export function openExternal(url: string) {
  if (/^https?:\/\//i.test(url)) void attempt(openUrl(url));
}

export async function pickFolder(title: string): Promise<string | null> {
  const picked = await attempt(open({ directory: true, multiple: false, title }));
  return typeof picked === "string" ? picked : null;
}

export async function pickFile(title: string, extensions: string[]): Promise<string | null> {
  const picked = await attempt(
    open({ multiple: false, directory: false, title, filters: [{ name: title, extensions }] }),
  );
  return typeof picked === "string" ? picked : null;
}
