import { useEffect, useRef, type ReactNode } from "react";

const MESSAGE_URL = /(https?:\/\/[^\s<>"']+)/g;

/**
 * Renders a stored message body: sanitized HTML when present, plain text
 * otherwise. Both the inbox and the local archive use this component, so a
 * saved copy reads exactly like a live one.
 */
export function MessageBody({
  text,
  html,
  onOpenLink,
}: {
  text: string;
  html?: string;
  onOpenLink: (url: string) => void;
}) {
  const container = useRef<HTMLDivElement>(null);

  useEffect(() => {
    const root = container.current;
    if (!root) return;

    // Senders style logos and call-to-action buttons as anchors too. Only the
    // plain text links get the app's blue treatment and the external-link
    // arrow; decorated anchors keep the design the sender intended.
    root.querySelectorAll<HTMLAnchorElement>('a[href^="http"]').forEach((anchor) => {
      const style = (anchor.getAttribute("style") ?? "").toLowerCase();
      const decorated =
        anchor.querySelector("img") !== null ||
        style.includes("background") ||
        /display\s*:\s*inline-block/.test(style);
      anchor.classList.toggle("mf-text-link", !decorated);
    });
  }, [html]);

  if (html) {
    return (
      <div
        ref={container}
        className="message-html"
        onClick={(event) => {
          const target = event.target;
          const anchor = target instanceof Element ? target.closest("a") : null;
          if (!anchor) return;

          // Never let a message navigate the app itself. Only web links are
          // handed to the native opener; mailto and relative links stay inert.
          event.preventDefault();
          const href = anchor.getAttribute("href") ?? "";
          if (/^https?:\/\//i.test(href)) onOpenLink(href);
        }}
        // Rust sanitizes this markup before it is stored. Scripts, handlers,
        // forms, frames, and remote CSS never reach this string.
        dangerouslySetInnerHTML={{ __html: html }}
      />
    );
  }

  const paragraphs = text
    .split(/\n\s*\n/)
    .map((paragraph) => paragraph.trim())
    .filter(Boolean);

  return (
    <>
      {paragraphs.map((paragraph, index) => (
        <p key={index} className="whitespace-pre-line">
          {linkify(paragraph, onOpenLink)}
        </p>
      ))}
    </>
  );
}

/**
 * Renders bare URLs in a plain-text body as controls.
 *
 * Bodies are stored as text, so a newsletter's unsubscribe URL would otherwise
 * be a line nobody can click.
 */
function linkify(text: string, onOpenLink: (url: string) => void): ReactNode[] {
  return text.split(MESSAGE_URL).map((part, index) => {
    if (index % 2 === 0) return part;

    // Sentence punctuation after a URL is not part of it.
    const url = part.replace(/[.,;:!?)\]]+$/, "");
    const trailing = part.slice(url.length);

    return (
      <span key={index}>
        <button type="button" className="inline-link" onClick={() => onOpenLink(url)}>
          {url}
        </button>
        {trailing}
      </span>
    );
  });
}
