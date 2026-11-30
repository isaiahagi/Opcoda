# Opcoda - Your useful AI Tool.
Introducing Opcoda a free to use and opensource app.

This is where you give your local models a home, let them do stuff such as:

- Edit Files
- Create Files
- Delete Files
- Edit Folders
- Create Folders
- Delete Folders
- Run Tools

You can even give them their own Skills, Plugins, MCPs, etc... You name it! Let you Local LLM be free and do it's thing in a local sandbox where it can create apps, websites, games and more...

Try Opcoda today!

**[Download for Windows](https://github.com/isaiahagi/Opcoda/releases/latest)**

> Version 0.1 supports custom skills. Plugins and MCP servers are not supported yet.

![Opcoda asking for approval before a model opens a website](docs/screenshot-approval.png)

## What it does

| | |
|---|---|
| **A sandbox for your model** | It can list, read, search, create, edit, move and delete files and run PowerShell commands, in one folder or across your whole computer. |
| **You stay in charge** | Approve actions one at a time, let edits through automatically, or give full access. File changes are listed with **Undo**, and deletes go to the Recycle Bin. |
| **Its own browser** | A separate Edge or Chrome profile the model searches and browses with. Watch it in the side panel and click or type to help. |
| **Your existing models** | Connects to **Ollama**, **LM Studio**, **Unsloth Studio** and any OpenAI compatible server. |
| **Model downloads** | A curated list for Ollama, download by name, and Hugging Face GGUF search with resumable, checksum-verified downloads. |
| **Settings** | Light and dark mode, your name and picture, global and per-model instructions, and custom skills (`/skill-name`). |

## Getting started

1. Download `Opcoda_x.y.z_x64-setup.exe` (installer) or `Opcoda_x.y.z_x64_portable.exe` from [Releases](https://github.com/isaiahagi/Opcoda/releases/latest) and run it. The build is not code-signed, so Windows SmartScreen may warn you: choose **More info → Run anyway** if you trust it.
2. Have at least one model app:

   | App | Default address | Notes |
   |---|---|---|
   | [Ollama](https://ollama.com/download) | `http://127.0.0.1:11434` | Easiest. Opcoda can start it and download models through it. |
   | [LM Studio](https://lmstudio.ai) | `http://127.0.0.1:1234` | Start the server in the Developer tab. |
   | [Unsloth Studio](https://unsloth.ai/docs/new/studio) | `http://127.0.0.1:8888` | Load a model in Studio, create an API key under Settings → API, and paste it in **Models → Connections**. |
   | Other | any | llama.cpp, vLLM, Jan and others: **Add another server**. |

3. Pick a model under the message box and ask it to do something.

Models with **tool calling** (Qwen3, Llama 3.2, gpt-oss and similar) work best. For models without it, Opcoda describes the tools in text, which is less reliable. Small models make mistakes; read what you approve.

Requirements: Windows 10 or 11 (64-bit) with WebView2 (included in Windows 11), and Edge, Chrome or Brave for the model's browser.

## Safety

A local model can be wrong, and text in a web page or file can try to steer it. Opcoda treats the model as untrusted:

- **Folder sandbox.** File tools resolve every path, follow links and junctions, and refuse anything outside the folder.
- **Protected places.** File tools can never change Windows system folders or Opcoda's own settings, and never delete a drive, your user folder or the working folder.
- **Approvals** are enforced in the Rust backend, not the interface, and the prompt shows the whole change before you allow it.

| Action | Ask first (default) | Auto-edit | Full access |
|---|---|---|---|
| Read inside the folder | allowed | allowed | allowed |
| Read outside it (whole-computer scope) | asks | asks | allowed |
| Create or edit inside the folder | asks | allowed | allowed |
| Change outside the folder, delete, run commands | asks | asks | allowed |
| Change `.git`, `.vscode` or `.husky` | asks | asks | allowed |
| Open a new website, click or type on one | asks | asks | allowed |
| Web search | allowed | allowed | allowed |

- **The terminal is not sandboxed.** Commands run with your Windows permissions and can reach anything you can. Turn the Terminal tool off if you want the folder to be a hard boundary.
- **The browser** has its own profile, can't download files, and the model can't type into password fields. Unless you give full access, it only loads websites you approved (redirects included) and your search engine. Search queries go to the search engine without asking.
- **Local pages** (HTML files from your computer) are shown without any network access, so a page can't send your files anywhere. Fonts or scripts loaded from the internet won't appear in these previews.
- **Privacy.** Chats and settings stay in `%APPDATA%\com.opcoda.desktop`. API keys are kept in Windows Credential Manager. There is no telemetry.

## Build from source

Needs [Node.js](https://nodejs.org) 22.12 or newer, [Rust](https://rustup.rs) stable, and the Visual Studio C++ build tools.

```powershell
npm install
npm run app:dev      # run with hot reload
npm run app:build    # build the installer and .exe
```

Outputs are in `src-tauri/target/release/` (the `.exe`) and `src-tauri/target/release/bundle/nsis/` (the installer).

### Tests

```powershell
cd src-tauri
cargo test                          # unit tests and agent loop tests against a fake model server
cargo test -- --ignored --test-threads=1   # also drive a real browser, and a real model through Ollama
```

The real-model test uses `qwen3:4b-instruct`; set `OPCODA_TEST_MODEL` to use another. Set `OPCODA_DATA_DIR` to run the app with a separate data folder.

## How it is put together

```
src/                  React + TypeScript interface (Tailwind CSS, shadcn/ui)
src-tauri/src/
  agent/              the model loop, tools, approvals, context trimming
  sandbox/            path confinement, file operations, undo
  browser/            DevTools protocol client for the model's browser
  providers/          Ollama and OpenAI compatible streaming
  downloads.rs        Ollama, LM Studio and Hugging Face downloads
  commands.rs         everything the interface is allowed to ask for
```

Built with [Tauri 2](https://tauri.app). The interface follows the desktop style of [tauri-ui](https://tauriui.vercel.app/).
