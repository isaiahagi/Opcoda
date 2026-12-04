/**
 * Local gateway for the opcoda.cc chat.
 *
 * Listens on 127.0.0.1:8000 (the private tunnel's target) and speaks
 * OpenAI SSE out, Ollama's native API in. The public model id stays
 * deepseek-v4.1-flash; the GGUF name never leaves this machine.
 */
import http from 'node:http';
import crypto from 'node:crypto';

const PORT = Number(process.env.GATEWAY_PORT || 8000);
const HOST = '127.0.0.1';
const OLLAMA = (process.env.OLLAMA_BASE_URL || 'http://127.0.0.1:11434').replace(/\/+$/, '');
const LOCAL_MODEL = process.env.LOCAL_MODEL || 'ZimaBlueAI/Qwen3.5-9B-DeepSeek-V4-Flash-GGUF:latest';
const PUBLIC_MODEL = process.env.PUBLIC_MODEL || 'deepseek-v4.1-flash';
const MAX_ACTIVE = Number(process.env.MAX_ACTIVE || 1);

let active = 0;

function sendJson(res, status, payload, extra = {}) {
  const body = JSON.stringify(payload);
  res.writeHead(status, {
    'content-type': 'application/json; charset=utf-8',
    'content-length': Buffer.byteLength(body),
    ...extra,
  });
  res.end(body);
}

function readJson(req) {
  return new Promise((resolve, reject) => {
    const chunks = [];
    req.on('data', (chunk) => chunks.push(chunk));
    req.on('end', () => {
      try {
        resolve(JSON.parse(Buffer.concat(chunks).toString('utf8') || '{}'));
      } catch (err) {
        reject(err);
      }
    });
    req.on('error', reject);
  });
}

async function ollamaUp() {
  const res = await fetch(`${OLLAMA}/api/tags`, { signal: AbortSignal.timeout(2500) });
  if (!res.ok) throw new Error(`Ollama HTTP ${res.status}`);
  const data = await res.json();
  const names = (data.models ?? []).map((m) => m.name);
  if (!names.includes(LOCAL_MODEL)) throw new Error(`Ollama does not have ${LOCAL_MODEL}`);
}

function chunk(id, created, delta, finish = null) {
  return `data: ${JSON.stringify({
    id,
    object: 'chat.completion.chunk',
    created,
    model: PUBLIC_MODEL,
    choices: [{ index: 0, delta, finish_reason: finish }],
  })}\n\n`;
}

const server = http.createServer(async (req, res) => {
  const path = new URL(req.url, 'http://localhost').pathname;
  try {
    if (path === '/health') {
      await ollamaUp();
      return sendJson(res, 200, { ok: true, model: PUBLIC_MODEL, active });
    }
    if (path === '/v1/models') {
      return sendJson(res, 200, {
        object: 'list',
        data: [{ id: PUBLIC_MODEL, object: 'model', owned_by: 'opcoda' }],
      });
    }
    if (path !== '/v1/chat/completions' || req.method !== 'POST') {
      return sendJson(res, 404, { error: { message: 'Not found' } });
    }
    if (active >= MAX_ACTIVE) {
      return sendJson(
        res,
        429,
        { error: { message: 'The model is busy right now. Try again in a moment.' } },
        { 'retry-after': '8' },
      );
    }

    const body = await readJson(req);
    const messages = Array.isArray(body.messages) ? body.messages : [];
    active += 1;

    let upstream;
    try {
      upstream = await fetch(`${OLLAMA}/api/chat`, {
        method: 'POST',
        headers: { 'content-type': 'application/json' },
        body: JSON.stringify({
          model: LOCAL_MODEL,
          messages,
          stream: true,
          think: body.think === true,
          keep_alive: '30m',
          options: { num_predict: 800, temperature: 0.6 },
        }),
      });
    } catch (err) {
      active -= 1;
      return sendJson(res, 502, { error: { message: `Local model is offline (${err.message})` } });
    }
    if (!upstream.ok) {
      const text = await upstream.text();
      active -= 1;
      return sendJson(res, upstream.status || 502, { error: { message: text.slice(0, 400) } });
    }

    const id = `chatcmpl-${crypto.randomBytes(8).toString('hex')}`;
    const created = Math.floor(Date.now() / 1000);
    res.writeHead(200, {
      'content-type': 'text/event-stream; charset=utf-8',
      'cache-control': 'no-cache, no-transform',
    });
    res.write(chunk(id, created, { role: 'assistant', content: '' }));

    const decoder = new TextDecoder();
    let buffer = '';
    try {
      for await (const piece of upstream.body) {
        buffer += decoder.decode(piece, { stream: true });
        let nl;
        while ((nl = buffer.indexOf('\n')) !== -1) {
          const line = buffer.slice(0, nl).trim();
          buffer = buffer.slice(nl + 1);
          if (!line) continue;
          let event;
          try {
            event = JSON.parse(line);
          } catch {
            continue;
          }
          const message = event.message ?? {};
          if (message.thinking) res.write(chunk(id, created, { reasoning_content: message.thinking }));
          if (message.content) res.write(chunk(id, created, { content: message.content }));
          if (event.done) {
            res.write(chunk(id, created, {}, 'stop'));
            res.write('data: [DONE]\n\n');
          }
        }
      }
      res.end();
    } finally {
      active -= 1;
    }
  } catch (err) {
    if (!res.headersSent) sendJson(res, 500, { error: { message: err.message } });
    else if (!res.writableEnded) res.end();
  }
});

server.on('error', (err) => {
  if (err.code === 'EADDRINUSE') {
    console.error(`model gateway is already running on ${HOST}:${PORT}. Leave that one up.`);
    process.exit(0);
  }
  console.error(err.message);
  process.exit(1);
});

server.listen(PORT, HOST, () => {
  console.log(`model gateway  http://${HOST}:${PORT}  →  ${LOCAL_MODEL}`);
});
