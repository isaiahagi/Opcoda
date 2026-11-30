// Mirrors the Rust types in src-tauri/src.

export type ProviderKind = "ollama" | "lmstudio" | "unsloth" | "openai";
export type Theme = "light" | "dark" | "system";
export type Scope = "folder" | "computer";
export type ApprovalMode = "ask" | "edits" | "full";
export type SearchEngine = "duckduckgo" | "bing" | "google" | "brave";

export interface ProviderConfig {
  id: string;
  kind: ProviderKind;
  name: string;
  baseUrl: string;
  enabled: boolean;
}

export interface ModelRef {
  providerId: string;
  model: string;
}

export interface ToolToggles {
  files: boolean;
  terminal: boolean;
  browser: boolean;
  skills: boolean;
}

export interface Settings {
  profile: { name: string; avatar: string | null; about: string };
  theme: Theme;
  instructions: { global: string; perModel: Record<string, string> };
  generation: { temperature: number; contextLength: number; maxSteps: number };
  providers: ProviderConfig[];
  defaultModel: ModelRef | null;
  sandbox: {
    defaultFolder: string;
    defaultScope: Scope;
    defaultApproval: ApprovalMode;
    defaultTools: ToolToggles;
    commandTimeoutSecs: number;
  };
  browser: { headless: boolean; executable: string; searchEngine: SearchEngine };
  onboarded: boolean;
}

export interface ToolCall {
  id: string;
  name: string;
  arguments: unknown;
}

export type MessageStatus = "ok" | "error" | "denied" | "cancelled";

export interface Message {
  id: string;
  role: "user" | "assistant" | "tool";
  content: string;
  thinking?: string;
  toolCalls?: ToolCall[];
  toolCallId?: string;
  toolName?: string;
  status?: MessageStatus;
  error?: string;
  model?: string;
  stats?: {
    promptTokens: number | null;
    outputTokens: number | null;
    tokensPerSecond: number | null;
    durationMs: number;
  };
  createdAt: number;
}

export type ChangeKind = "create" | "modify" | "delete" | "move" | "mkdir";

export interface Change {
  id: string;
  kind: ChangeKind;
  path: string;
  to?: string;
  backup?: string;
  added: number;
  removed: number;
  createdAt: number;
  undone: boolean;
}

export interface Conversation {
  id: string;
  title: string;
  createdAt: number;
  updatedAt: number;
  model: ModelRef | null;
  workspace: { scope: Scope; folder: string };
  approval: ApprovalMode;
  tools: ToolToggles;
  messages: Message[];
  changes: Change[];
}

export interface Summary {
  id: string;
  title: string;
  updatedAt: number;
  messageCount: number;
}

export interface ChatConfig {
  model?: ModelRef;
  scope?: Scope;
  folder?: string;
  approval?: ApprovalMode;
  tools?: ToolToggles;
}

export interface ApprovalRequest {
  id: string;
  conversationId: string;
  callId: string;
  tool: string;
  risk: "read" | "write" | "delete" | "command" | "website" | "interact" | "safe";
  title: string;
  detail: string;
  preview: string | null;
  diff: boolean;
  rememberLabel: string;
}

export type Decision = { choice: "once" } | { choice: "chat" } | { choice: "deny"; note: string };

export interface Skill {
  id: string;
  name: string;
  description: string;
  instructions: string;
  enabled: boolean;
}

export interface ModelInfo {
  id: string;
  sizeBytes: number | null;
  family: string | null;
  parameters: string | null;
  quantization: string | null;
  contextLength: number | null;
  supportsTools: boolean | null;
  vision: boolean;
  loaded: boolean | null;
}

export interface RuntimeStatus {
  providerId: string;
  state: "running" | "needsKey" | "stopped";
  installed: boolean;
  canStart: boolean;
  version: string | null;
}

export interface ProviderModels {
  status: RuntimeStatus;
  models: ModelInfo[];
  error: string | null;
}

export interface Download {
  id: string;
  kind: "ollama" | "lmstudio" | "file";
  name: string;
  status: "downloading" | "completed" | "failed" | "cancelled";
  message: string;
  completed: number;
  total: number;
  bytesPerSecond: number;
  destination: string | null;
  startedAt: number;
}

export interface HfModel {
  id: string;
  downloads: number;
  likes: number;
  pipeline: string | null;
  gated: boolean;
}

export interface HfFile {
  path: string;
  size: number;
  sha256: string | null;
}

export interface HfVariant {
  name: string;
  quantization: string | null;
  size: number;
  files: HfFile[];
  ollamaModel: string | null;
  projector: boolean;
}

export interface FileEntry {
  name: string;
  path: string;
  isDir: boolean;
  isLink: boolean;
  size: number;
}

export interface FilePreview {
  path: string;
  content: string;
  truncated: boolean;
  binary: boolean;
  size: number;
}

export interface BrowserView {
  url: string;
  title: string;
  image: string;
  width: number;
  height: number;
}

export type BrowserInput =
  | { type: "click"; x: number; y: number }
  | { type: "scroll"; x: number; y: number; deltaY: number }
  | { type: "text"; text: string }
  | { type: "key"; key: string }
  | { type: "back" }
  | { type: "reload" };

export interface Bootstrap {
  settings: Settings;
  conversations: Summary[];
  skills: Skill[];
  downloads: Download[];
  running: string[];
  approvals: ApprovalRequest[];
  defaultFolder: string;
  dataFolder: string;
  keys: string[];
  totalMemoryBytes: number;
  version: string;
  warning: string | null;
}

export type AppEvent =
  | { type: "runStarted"; conversationId: string }
  | { type: "assistantStart"; conversationId: string; messageId: string; model: string }
  | { type: "delta"; conversationId: string; messageId: string; content: string | null; thinking: string | null }
  | { type: "assistantDiscard"; conversationId: string; messageId: string }
  | { type: "message"; conversationId: string; message: Message }
  | { type: "toolStart"; conversationId: string; callId: string }
  | { type: "approval"; conversationId: string; request: ApprovalRequest }
  | { type: "approvalResolved"; conversationId: string; requestId: string }
  | { type: "change"; conversationId: string; change: Change }
  | { type: "conversation"; summary: Summary }
  | { type: "browserChanged" }
  | { type: "notice"; conversationId: string; text: string }
  | { type: "runFinished"; conversationId: string; outcome: "complete" | "cancelled" | "error" | "limit"; error: string | null }
  | { type: "download"; download: Download };
