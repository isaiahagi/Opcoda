// Popular models in the Ollama library. Sizes are the download sizes listed on ollama.com
// (checked November 2026); where a tag lists a range, the larger figure is used.

export interface CatalogModel {
  id: string;
  title: string;
  description: string;
  gigabytes: number;
  tools: boolean;
  vision?: boolean;
  thinking?: boolean;
  category: "General" | "Coding" | "Reasoning" | "Small & fast";
}

export const CATALOG: CatalogModel[] = [
  { id: "llama3.2:1b", title: "Llama 3.2 1B", description: "Tiny and quick for simple chat on any machine.", gigabytes: 1.3, tools: true, category: "Small & fast" },
  { id: "llama3.2:3b", title: "Llama 3.2 3B", description: "A light all-rounder that answers quickly.", gigabytes: 2.0, tools: true, category: "Small & fast" },
  { id: "granite4:micro", title: "Granite 4 Micro", description: "Compact model from IBM built for tool use.", gigabytes: 2.1, tools: true, category: "Small & fast" },
  { id: "phi4-mini:3.8b", title: "Phi-4 Mini", description: "Small model from Microsoft with solid reasoning.", gigabytes: 2.5, tools: true, category: "Small & fast" },
  { id: "qwen3:4b", title: "Qwen3 4B", description: "A good first agent model for modest hardware.", gigabytes: 2.5, tools: true, thinking: true, category: "General" },
  { id: "qwen3.5:4b", title: "Qwen3.5 4B", description: "Newer Qwen with image understanding.", gigabytes: 4.0, tools: true, vision: true, thinking: true, category: "General" },
  { id: "mistral:7b", title: "Mistral 7B", description: "Dependable general model from Mistral AI.", gigabytes: 4.4, tools: true, category: "General" },
  { id: "qwen3:8b", title: "Qwen3 8B", description: "Stronger at multi-step tasks and tools.", gigabytes: 5.2, tools: true, thinking: true, category: "General" },
  { id: "qwen3.5:9b", title: "Qwen3.5 9B", description: "Capable all-rounder with vision.", gigabytes: 7.6, tools: true, vision: true, thinking: true, category: "General" },
  { id: "gemma4:12b", title: "Gemma 4 12B", description: "Google's open model with vision and reasoning.", gigabytes: 8.0, tools: true, vision: true, thinking: true, category: "General" },
  { id: "qwen2.5-coder:7b", title: "Qwen2.5 Coder 7B", description: "Focused on writing and fixing code.", gigabytes: 4.7, tools: true, category: "Coding" },
  { id: "qwen2.5-coder:14b", title: "Qwen2.5 Coder 14B", description: "Better code quality if you have the memory.", gigabytes: 9.0, tools: true, category: "Coding" },
  { id: "devstral:24b", title: "Devstral 24B", description: "Built for coding agents. Needs a strong machine.", gigabytes: 14, tools: true, category: "Coding" },
  { id: "qwen3-coder:30b", title: "Qwen3 Coder 30B", description: "Large coding model for high-memory machines.", gigabytes: 19, tools: true, category: "Coding" },
  { id: "deepseek-r1:8b", title: "DeepSeek R1 8B", description: "Thinks step by step before answering.", gigabytes: 5.2, tools: true, thinking: true, category: "Reasoning" },
  { id: "deepseek-r1:14b", title: "DeepSeek R1 14B", description: "Deeper reasoning, slower replies.", gigabytes: 9.0, tools: true, thinking: true, category: "Reasoning" },
  { id: "gpt-oss:20b", title: "gpt-oss 20B", description: "OpenAI's open-weight reasoning model.", gigabytes: 14, tools: true, thinking: true, category: "Reasoning" },
];

export type Fit = "good" | "tight" | "large";

/** A rough guide from model size and system memory. A GPU changes speed, not much else. */
export function fitFor(gigabytes: number, memoryBytes: number): Fit {
  const memory = memoryBytes / 1024 ** 3;
  const needed = gigabytes * 1.25 + 1.5;
  if (needed <= memory * 0.58) return "good";
  if (needed <= memory * 0.8) return "tight";
  return "large";
}
