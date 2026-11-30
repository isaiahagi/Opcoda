import type { ApprovalMode, Scope, ToolToggles } from "./types";

export const SCOPES: { value: Scope; label: string; description: string }[] = [
  { value: "folder", label: "This folder only", description: "A sandbox: file tools can't leave the working folder." },
  { value: "computer", label: "Whole computer", description: "File tools can reach anything your account can." },
];

export const APPROVAL_MODES: { value: ApprovalMode; label: string; description: string }[] = [
  { value: "ask", label: "Ask first", description: "You approve changes, commands and new websites." },
  { value: "edits", label: "Auto-edit", description: "Edits in the folder are automatic. Deletes, commands and websites still ask." },
  { value: "full", label: "Full access", description: "Never asks." },
];

export const TOOL_LABELS: { key: keyof ToolToggles; label: string; description: string }[] = [
  { key: "files", label: "Files", description: "Read, create, edit, move and delete" },
  { key: "terminal", label: "Terminal", description: "Run commands. Not limited to the folder." },
  { key: "browser", label: "Browser", description: "Its own browser to search and use websites" },
  { key: "skills", label: "Skills", description: "Load your custom skills when useful" },
];
