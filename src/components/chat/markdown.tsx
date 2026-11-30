import { Check, Copy } from "lucide-react";
import { isValidElement, memo, type ReactNode, useState } from "react";
import ReactMarkdown, { type Components } from "react-markdown";
import rehypeHighlight from "rehype-highlight";
import remarkGfm from "remark-gfm";
import { openExternal } from "@/lib/api";

export function CopyButton({ text, label = "Copy" }: { text: () => string; label?: string }) {
  const [copied, setCopied] = useState(false);
  return (
    <button
      type="button"
      aria-label={label}
      title={label}
      onClick={() => {
        void navigator.clipboard.writeText(text()).then(() => {
          setCopied(true);
          setTimeout(() => setCopied(false), 1400);
        });
      }}
      className="grid size-6 place-items-center rounded text-muted-foreground transition-colors hover:bg-accent hover:text-foreground"
    >
      {copied ? <Check className="size-3.5 text-success" /> : <Copy className="size-3.5" />}
    </button>
  );
}

function textOf(node: ReactNode): string {
  if (typeof node === "string" || typeof node === "number") return String(node);
  if (Array.isArray(node)) return node.map(textOf).join("");
  if (isValidElement<{ children?: ReactNode }>(node)) return textOf(node.props.children);
  return "";
}

const components: Components = {
  pre({ children }) {
    const code = isValidElement<{ className?: string }>(children) ? children : null;
    const language = code?.props.className?.match(/language-([\w+-]+)/)?.[1];
    return (
      <div className="code-block overflow-hidden rounded-lg border bg-card">
        <div className="flex h-8 items-center justify-between border-b bg-muted/50 pr-1.5 pl-3">
          <span className="font-mono text-[11px] text-muted-foreground">{language ?? "text"}</span>
          <CopyButton text={() => textOf(children).replace(/\n$/, "")} label="Copy code" />
        </div>
        <pre className="selectable !m-0 overflow-x-auto p-3 font-mono text-[12.5px] leading-relaxed">{children}</pre>
      </div>
    );
  },
  a({ href, children }) {
    // Links open in the user's browser, never inside the app window.
    return (
      <a
        href={href}
        title={href}
        onClick={(event) => {
          event.preventDefault();
          if (href) openExternal(href);
        }}
        onAuxClick={(event) => event.preventDefault()}
      >
        {children}
      </a>
    );
  },
  img({ src, alt }) {
    // Remote images are never loaded: a model could hide data in their address.
    return (
      <span className="rounded border bg-muted px-1.5 py-0.5 text-xs text-muted-foreground">
        Image: {alt || (typeof src === "string" ? src : "blocked")}
      </span>
    );
  },
};

export const Markdown = memo(function Markdown({ text }: { text: string }) {
  return (
    <div className="prose-chat selectable">
      <ReactMarkdown remarkPlugins={[remarkGfm]} rehypePlugins={[[rehypeHighlight, { detect: false }]]} components={components}>
        {text}
      </ReactMarkdown>
    </div>
  );
});
