const $ = (id) => document.getElementById(id);

const els = {
  thread: $('thread'),
  empty: $('empty-state'),
  input: $('input'),
  form: $('composer'),
  send: $('send'),
  stop: $('stop'),
  hint: $('composer-hint'),
  model: $('model-label'),
  provider: $('provider-label'),
  bridgeState: $('bridge-state'),
  bridgeText: $('bridge-text'),
  settings: $('settings'),
  scrim: $('scrim'),
  settingsOpen: $('settings-open'),
  settingsClose: $('settings-close'),
  thinking: $('thinking'),
  clear: $('clear'),
};

let config = { model: 'deepseek-v4.1-flash', provider: 'opcoda' };
let messages = [];
let streaming = false;
let controller = null;

function newSessionId() {
  return crypto.randomUUID().replaceAll('-', '').slice(0, 32);
}
let sessionId = localStorage.getItem('opcoda-session') || newSessionId();
localStorage.setItem('opcoda-session', sessionId);

/* ------------------------------------------------------------------------ */
/* Rendering                                                                */
/* ------------------------------------------------------------------------ */

const ESCAPES = { '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' };
const escapeHtml = (text) => String(text).replace(/[&<>"']/g, (char) => ESCAPES[char]);

function setContent(node, text) {
  // Escape first, then lift fenced code blocks into readable <pre> elements.
  const safe = escapeHtml(text);
  node.innerHTML = safe.replace(
    /```([A-Za-z0-9_+-]*)\n([\s\S]*?)```/g,
    (_, _lang, code) => `<pre><code>${code.replace(/\n$/, '')}</code></pre>`,
  );
}

function scrollToBottom() {
  const chat = $('chat');
  chat.scrollTop = chat.scrollHeight;
}

function addMessage(role, text = '', { error = false } = {}) {
  const article = document.createElement('article');
  article.className = `message ${error ? 'error' : role}`;

  const label = document.createElement('span');
  label.className = 'message-role';
  label.textContent = error ? 'Connection' : role === 'user' ? 'You' : config.model;

  const body = document.createElement('div');
  body.className = 'message-body';

  article.append(label, body);
  els.thread.append(article);
  els.empty.hidden = true;
  els.thread.classList.add('visible');

  if (text) setContent(body, text);
  scrollToBottom();
  return { article, body };
}

/* ------------------------------------------------------------------------ */
/* Streaming                                                                */
/* ------------------------------------------------------------------------ */

function setStreaming(active) {
  streaming = active;
  els.send.disabled = active;
  els.stop.hidden = !active;
  els.hint.textContent = active ? 'Streaming reply…' : 'Enter to send · Shift+Enter for a new line';
}

async function streamReply() {
  const reply = { role: 'assistant', content: '' };
  messages.push(reply);
  const { article, body } = addMessage('assistant');
  body.classList.add('caret');

  let reasoningText = '';
  let reasoningNode = null;
  let reasoningBody = null;

  setStreaming(true);
  controller = new AbortController();

  try {
    const response = await fetch('/api/chat', {
      method: 'POST',
      headers: {
        'content-type': 'application/json',
        'x-session-id': sessionId,
      },
      body: JSON.stringify({ messages, thinking: els.thinking.checked }),
      signal: controller.signal,
    });

    if (!response.ok) {
      const payload = await response.json().catch(() => ({}));
      throw new Error(payload.error?.message || `Request failed (${response.status})`);
    }

    const reader = response.body.getReader();
    const decoder = new TextDecoder();
    let buffer = '';

    for (;;) {
      const { value, done } = await reader.read();
      if (done) break;
      buffer += decoder.decode(value, { stream: true });

      let separator;
      while ((separator = buffer.indexOf('\n\n')) !== -1) {
        const block = buffer.slice(0, separator);
        buffer = buffer.slice(separator + 2);
        const line = block.split('\n').find((part) => part.startsWith('data:'));
        if (!line) continue;

        const payload = line.slice(5).trim();
        if (!payload || payload === '[DONE]') continue;

        let chunk;
        try {
          chunk = JSON.parse(payload);
        } catch {
          continue;
        }
        if (chunk.error) throw new Error(chunk.error.message || 'The stream failed.');

        const delta = chunk.choices?.[0]?.delta ?? {};
        if (delta.content) {
          reply.content += delta.content;
          setContent(body, reply.content);
          scrollToBottom();
        }
        if (delta.reasoning_content) {
          reasoningText += delta.reasoning_content;
          if (!reasoningNode) {
            reasoningNode = document.createElement('details');
            reasoningNode.className = 'reasoning';
            const summary = document.createElement('summary');
            summary.textContent = 'Thinking';
            reasoningBody = document.createElement('div');
            reasoningNode.append(summary, reasoningBody);
            article.insertBefore(reasoningNode, body);
          }
          reasoningBody.textContent = reasoningText;
          scrollToBottom();
        }
      }
    }

    if (!reply.content && !reasoningText) {
      setContent(body, '(no reply)');
    }
  } catch (err) {
    if (err.name === 'AbortError') {
      if (!reply.content) article.remove();
      addMessage('assistant', reply.content ? `${reply.content}\n\n[stopped]` : '[stopped]');
      messages[messages.length - 1] = { role: 'assistant', content: reply.content || '[stopped]' };
    } else {
      if (!reply.content) messages.pop();
      addMessage(null, err.message, { error: true });
      if (!reply.content) article.remove();
    }
  } finally {
    body.classList.remove('caret');
    controller = null;
    setStreaming(false);
    els.input.focus();
  }
}

async function send(text) {
  const content = String(text ?? '').trim();
  if (!content || streaming) return;

  messages.push({ role: 'user', content });
  addMessage('user', content);
  els.input.value = '';
  resizeInput();
  await streamReply();
}

/* ------------------------------------------------------------------------ */
/* Composer + settings                                                      */
/* ------------------------------------------------------------------------ */

function resizeInput() {
  els.input.style.height = 'auto';
  els.input.style.height = `${Math.min(els.input.scrollHeight, 180)}px`;
}

els.form.addEventListener('submit', (event) => {
  event.preventDefault();
  send(els.input.value);
});

els.input.addEventListener('input', resizeInput);
els.input.addEventListener('keydown', (event) => {
  if (event.key === 'Enter' && !event.shiftKey && !event.isComposing) {
    event.preventDefault();
    send(els.input.value);
  }
});

els.stop.addEventListener('click', () => controller?.abort());

for (const button of document.querySelectorAll('[data-prompt]')) {
  button.addEventListener('click', () => {
    els.input.value = button.dataset.prompt;
    resizeInput();
    els.input.focus();
  });
}

function openSettings(open) {
  els.settings.setAttribute('aria-hidden', String(!open));
  els.settings.classList.toggle('open', open);
  els.scrim.hidden = !open;
  els.settingsOpen.setAttribute('aria-expanded', String(open));
  if (open) els.settingsClose.focus();
  else els.settingsOpen.focus();
}

els.settingsOpen.addEventListener('click', () => openSettings(true));
els.settingsClose.addEventListener('click', () => openSettings(false));
els.scrim.addEventListener('click', () => openSettings(false));
document.addEventListener('keydown', (event) => {
  if (event.key === 'Escape' && !els.scrim.hidden) openSettings(false);
});

els.clear.addEventListener('click', () => {
  if (streaming) controller?.abort();
  messages = [];
  sessionId = newSessionId();
  localStorage.setItem('opcoda-session', sessionId);
  els.thread.replaceChildren();
  els.thread.classList.remove('visible');
  els.empty.hidden = false;
  openSettings(false);
  els.input.focus();
});

/* ------------------------------------------------------------------------ */
/* Boot                                                                     */
/* ------------------------------------------------------------------------ */

async function loadInfo() {
  try {
    const response = await fetch('/api/config');
    config = await response.json();
    els.model.textContent = config.model;
    els.provider.textContent = config.provider;
    $('cfg-model').textContent = config.model;
    $('cfg-provider').textContent = config.provider;
    $('cfg-upstream').textContent = config.upstream || '—';
    $('cfg-identity').textContent = config.identity || '—';
    els.input.placeholder = `Message ${config.model}`;
  } catch {
    /* keep the defaults shown in the markup */
  }

  try {
    const response = await fetch('/api/health');
    const health = await response.json();
    const online = Boolean(health.upstream?.reachable);
    els.bridgeState.className = `bridge-state ${online ? 'online' : 'offline'}`;
    els.bridgeText.textContent = online ? 'bridge online' : 'bridge offline';
    els.bridgeState.title = online ? 'DeepSeek bridge is reachable' : health.upstream?.detail || 'Bridge unreachable';
  } catch {
    els.bridgeState.className = 'bridge-state offline';
    els.bridgeText.textContent = 'bridge offline';
  }
}

loadInfo();
resizeInput();
