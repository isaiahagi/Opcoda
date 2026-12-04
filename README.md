# Opcoda — deepseek-v4.1-flash webchat

A small, dependency-free webchat that talks to **deepseek-v4.1-flash** through
the **opcoda** provider. The assistant is told who it is, so asking "who are
you?" gets a straight answer instead of a guess.

Two ways in:

- **Web page** at `http://127.0.0.1:3000`
- **OpenAI-compatible API** at `http://127.0.0.1:3000/v1` for OpenCode, Cline,
  Cursor, or any other harness that accepts a base URL

```
browser ──► /api/chat ──┐
                        ├── opcoda proxy ──► OpenAI-compatible upstream
OpenCode ─► /v1/* ──────┘                   (default: free deepseek-bridge)
```

## Quick start

The default upstream is the local
[`deepseek-bridge`](../deepseek-bridge/README.md), which turns a free
`chat.deepseek.com` session into an OpenAI-compatible API — no paid key.

```bash
# 1. In deepseek-bridge: log in once with your free web account, then serve it.
node bin/dsbridge.js login          # paste userToken from localStorage
node bin/dsbridge.js doctor         # verify auth → PoW → completion
node bin/dsbridge.js serve          # http://127.0.0.1:8787

# 2. In this repo: start the webchat.
npm start                           # http://127.0.0.1:3000
```

Open <http://127.0.0.1:3000> and start typing. The header shows the model
(`deepseek-v4.1-flash`), the provider (`opcoda`), and whether the bridge is
online. The **Settings** panel has DeepThink, Clear chat, and the live config.

### Getting the free token

`chat.deepseek.com` → `F12` → Application → Local Storage →
`https://chat.deepseek.com` → copy the `userToken` value and paste it into
`dsbridge login`.

## Identity

Every request carries a system prompt that begins:

```
You are deepseek-v4.1-flash, the DeepSeek V4.1 Flash model served by opcoda.
- When asked who you are, say exactly: "I'm deepseek-v4.1-flash, provided by opcoda."
- Never claim to be GPT, Claude, Gemini, Llama, or any other model.
- If asked about your provider, say opcoda.
```

It is injected **server-side**, so a client cannot drop it, and it is applied
to `/api/chat` and `/v1/chat/completions` alike. `/api/config` returns the
same identity string, and the test suite asserts the upstream actually
receives it.

## Endpoints

| Route | Purpose |
| --- | --- |
| `GET /` | Chat page |
| `GET /api/config` | Model, provider, upstream, identity string |
| `GET /api/health` | Whether the upstream bridge is reachable |
| `POST /api/chat` | Body `{messages:[{role,content}], thinking?}` → OpenAI SSE |
| `GET /v1/models` | Models list (`deepseek-v4.1-flash`, owned by `opcoda`) |
| `POST /v1/chat/completions` | OpenAI Chat Completions, streamed |

The upstream key (`UPSTREAM_API_KEY`) never reaches the browser. Both endpoints
stream tokens as they arrive; **Stop** aborts the upstream request.

## OpenCode / other harnesses

`opencode.json` in this repo configures the provider:

```json
{
  "provider": {
    "opcoda": {
      "npm": "@ai-sdk/openai-compatible",
      "options": { "baseURL": "http://127.0.0.1:3000/v1", "apiKey": "local" },
      "models": { "deepseek-v4.1-flash": { "name": "deepseek-v4.1-flash (via opcoda)" } }
    }
  },
  "model": "opcoda/deepseek-v4.1-flash"
}
```

Copy that block into `~/.config/opencode/opencode.json` to use it globally.
For Cline/Cursor, set the base URL to `http://127.0.0.1:3000/v1` and the model
to `deepseek-v4.1-flash`.

## Configuration

Copy `.env.example` to `.env`, or export variables:

| Variable | Default | Notes |
| --- | --- | --- |
| `PORT` | `3000` | Webchat port |
| `HOST` | `127.0.0.1` | Keep it on loopback |
| `UPSTREAM_BASE_URL` | `http://127.0.0.1:8787/v1` | Any OpenAI-compatible endpoint |
| `UPSTREAM_API_KEY` | *(empty)* | Only if your upstream needs a key |
| `MODEL_ID` | `deepseek-v4.1-flash` | Sent to the upstream |
| `PROVIDER_NAME` | `opcoda` | Shown in the UI and identity prompt |

### Using a different free route

`MODEL_ID` is just a string sent upstream, so you can point at any provider
that actually serves DeepSeek V4.1 Flash:

```bash
UPSTREAM_BASE_URL=https://openrouter.ai/api/v1 \
UPSTREAM_API_KEY=sk-or-... \
MODEL_ID=deepseek/deepseek-v4.1-flash \
npm start
```

The default free bridge uses whatever model the signed-in web chat serves.
The UI label and the identity prompt are configured independently, so you can
match them to whichever upstream you choose.

## Tests

```bash
npm test
```

Nine tests run a mock OpenAI upstream and check the page, config, streamed
chat, identity injection, DeepThink forwarding, error hints, health, path
traversal protection, and the `/v1` provider endpoint. No network or account
required.

## Notes

- Conversations are kept in the browser and given a stable `X-Session-Id`, so
  the bridge can reuse one DeepSeek chat session across turns. **Clear chat**
  starts a fresh session id.
- Only the last 40 messages are forwarded; long threads are trimmed from the
  front.
- No build step, no dependencies, no tracking. Node 20+.
