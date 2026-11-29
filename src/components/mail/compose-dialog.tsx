import {
  useEffect,
  useRef,
  useState,
  type CSSProperties,
  type PointerEvent as ReactPointerEvent,
} from "react";
import {
  ArrowUp,
  Bold,
  Italic,
  Link2,
  List,
  ListOrdered,
  Loader2,
  Paperclip,
  Save,
  Smile,
  Strikethrough,
  Trash2,
  Underline,
  X,
} from "lucide-react";
import { Button } from "@/components/ui/button";
import { Dialog, DialogContent, DialogTitle, DialogDescription } from "@/components/ui/dialog";
import {
  useAccounts,
  useMessageAction,
  usePickAttachments,
  useSaveDraft,
  useSendMessage,
} from "@/hooks/use-mail-data";
import { providerBrand, type AttachmentInfo, type OutgoingMail } from "@/types/domain";
import { useMail } from "./mail-context";
import { IconButton, ProviderIcon } from "./mail-primitives";

/** A small, curated set that covers everyday replies without a huge picker. */
const EMOJI = [
  "😀",
  "😄",
  "😊",
  "🙂",
  "😉",
  "😍",
  "😘",
  "😎",
  "🤝",
  "👍",
  "🙏",
  "👏",
  "🎉",
  "🔥",
  "✅",
  "💡",
  "📌",
  "📎",
  "📅",
  "⏰",
  "☕",
  "🌿",
  "✨",
  "❤️",
  "💚",
  "💙",
  "😢",
  "😮",
  "🤔",
  "👌",
  "🚀",
  "📈",
];

/** The compose window is a floating panel the user can drag and resize. */
const COMPOSE_DEFAULT_WIDTH = 680;
const COMPOSE_DEFAULT_HEIGHT = 660;
const COMPOSE_MIN_WIDTH = 380;
const COMPOSE_MIN_HEIGHT = 420;
const COMPOSE_MARGIN = 8;

type ComposeRect = { x: number; y: number; width: number; height: number };
type ComposeGesture = {
  mode: "move" | "resize";
  startX: number;
  startY: number;
  rect: ComposeRect;
};

function clamp(value: number, min: number, max: number): number {
  return Math.min(Math.max(value, min), Math.max(min, max));
}

function defaultComposeRect(): ComposeRect {
  const width = Math.min(COMPOSE_DEFAULT_WIDTH, window.innerWidth - COMPOSE_MARGIN * 2);
  const height = Math.min(COMPOSE_DEFAULT_HEIGHT, window.innerHeight - COMPOSE_MARGIN * 4);
  return {
    x: Math.max(COMPOSE_MARGIN, Math.round((window.innerWidth - width) / 2)),
    y: Math.max(COMPOSE_MARGIN, Math.round((window.innerHeight - height) / 2)),
    width,
    height,
  };
}

/** Keeps a remembered panel inside a viewport that may have shrunk since. */
function fitComposeRect(rect: ComposeRect): ComposeRect {
  const width = clamp(
    rect.width,
    COMPOSE_MIN_WIDTH,
    Math.max(COMPOSE_MIN_WIDTH, window.innerWidth - COMPOSE_MARGIN * 2),
  );
  const height = clamp(
    rect.height,
    COMPOSE_MIN_HEIGHT,
    Math.max(COMPOSE_MIN_HEIGHT, window.innerHeight - COMPOSE_MARGIN * 2),
  );
  return {
    width,
    height,
    x: clamp(
      rect.x,
      COMPOSE_MARGIN,
      Math.max(COMPOSE_MARGIN, window.innerWidth - width - COMPOSE_MARGIN),
    ),
    y: clamp(
      rect.y,
      COMPOSE_MARGIN,
      Math.max(COMPOSE_MARGIN, window.innerHeight - height - COMPOSE_MARGIN),
    ),
  };
}

export function ComposeDialog() {
  const { composeOpen, setComposeOpen, composeMode, composeDraft } = useMail();
  const accounts = useAccounts();
  const send = useSendMessage();
  const saveDraft = useSaveDraft();
  const pickAttachments = usePickAttachments();
  const messageAction = useMessageAction();
  const accountsRef = useRef(accounts);
  accountsRef.current = accounts;

  const [ccOpen, setCcOpen] = useState(false);
  const [bccOpen, setBccOpen] = useState(false);
  const [sender, setSender] = useState("");
  const [to, setTo] = useState("");
  const [cc, setCc] = useState("");
  const [bcc, setBcc] = useState("");
  const [subject, setSubject] = useState("");
  const [attachments, setAttachments] = useState<AttachmentInfo[]>([]);
  const [draftMessageId, setDraftMessageId] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [note, setNote] = useState<string | null>(null);
  const [dirty, setDirty] = useState(false);
  const [linkOpen, setLinkOpen] = useState(false);
  const [linkUrl, setLinkUrl] = useState("");
  const [emojiOpen, setEmojiOpen] = useState(false);
  const [rect, setRect] = useState<ComposeRect | null>(null);
  const [gesture, setGesture] = useState<ComposeGesture["mode"] | null>(null);
  const gestureRef = useRef<ComposeGesture | null>(null);

  const editorRef = useRef<HTMLDivElement>(null);
  const savedRange = useRef<Range | null>(null);

  const senderAccount = accounts.find((account) => account.id === sender);
  const busy = send.isPending || saveDraft.isPending;

  // Every opening starts from the draft the caller passed (Reply, Forward, an
  // existing draft, or nothing), never from the previous message.
  useEffect(() => {
    if (!composeOpen) return;

    const list = accountsRef.current;
    const preferred =
      composeDraft.accountId && list.some((account) => account.id === composeDraft.accountId)
        ? composeDraft.accountId
        : (list[0]?.id ?? "");

    setSender(preferred);
    setTo(composeDraft.to ?? "");
    setCc(composeDraft.cc ?? "");
    setBcc(composeDraft.bcc ?? "");
    setSubject(composeDraft.subject ?? "");
    setCcOpen(Boolean(composeDraft.cc));
    setBccOpen(Boolean(composeDraft.bcc));
    setAttachments(composeDraft.attachments ? [...composeDraft.attachments] : []);
    setDraftMessageId(composeDraft.draftMessageId ?? null);
    setError(null);
    setNote(null);
    setDirty(false);
    setLinkOpen(false);
    setEmojiOpen(false);
    savedRange.current = null;

    // The editor stays uncontrolled so the caret is never moved by React.
    if (editorRef.current) {
      editorRef.current.innerHTML = textToHtml(composeDraft.body ?? "");
    }
  }, [composeOpen, composeDraft]);

  // Clicking anywhere outside the formatting tools closes their popovers.
  useEffect(() => {
    if (!linkOpen && !emojiOpen) return;

    function onPointerDown(event: PointerEvent) {
      const target = event.target;
      if (target instanceof Element && target.closest(".compose-tool")) return;
      setLinkOpen(false);
      setEmojiOpen(false);
    }

    window.addEventListener("pointerdown", onPointerDown);
    return () => window.removeEventListener("pointerdown", onPointerDown);
  }, [linkOpen, emojiOpen]);

  // Opening the composer gives it a centred panel size; later openings reuse
  // the size and position the user left behind.
  useEffect(() => {
    if (!composeOpen) return;
    setRect((current) => (current ? fitComposeRect(current) : defaultComposeRect()));
  }, [composeOpen]);

  // A shrinking window must not strand the panel off screen.
  useEffect(() => {
    if (!composeOpen) return;

    function onResize() {
      setRect((current) => (current ? fitComposeRect(current) : current));
    }

    window.addEventListener("resize", onResize);
    return () => window.removeEventListener("resize", onResize);
  }, [composeOpen]);

  // Dragging the heading and the corner handle both follow the pointer on the
  // window, so the gesture survives leaving the panel.
  useEffect(() => {
    function onPointerMove(event: PointerEvent) {
      const active = gestureRef.current;
      if (!active) return;
      const dx = event.clientX - active.startX;
      const dy = event.clientY - active.startY;
      const start = active.rect;

      setRect((current) => {
        if (!current) return current;
        if (active.mode === "move") {
          return {
            ...start,
            x: clamp(
              start.x + dx,
              COMPOSE_MARGIN,
              Math.max(COMPOSE_MARGIN, window.innerWidth - start.width - COMPOSE_MARGIN),
            ),
            y: clamp(
              start.y + dy,
              COMPOSE_MARGIN,
              Math.max(COMPOSE_MARGIN, window.innerHeight - start.height - COMPOSE_MARGIN),
            ),
          };
        }
        return {
          ...start,
          width: clamp(
            start.width + dx,
            COMPOSE_MIN_WIDTH,
            Math.max(COMPOSE_MIN_WIDTH, window.innerWidth - start.x - COMPOSE_MARGIN),
          ),
          height: clamp(
            start.height + dy,
            COMPOSE_MIN_HEIGHT,
            Math.max(COMPOSE_MIN_HEIGHT, window.innerHeight - start.y - COMPOSE_MARGIN),
          ),
        };
      });
    }

    function onPointerUp() {
      if (!gestureRef.current) return;
      gestureRef.current = null;
      setGesture(null);
    }

    window.addEventListener("pointermove", onPointerMove);
    window.addEventListener("pointerup", onPointerUp);
    window.addEventListener("pointercancel", onPointerUp);
    return () => {
      window.removeEventListener("pointermove", onPointerMove);
      window.removeEventListener("pointerup", onPointerUp);
      window.removeEventListener("pointercancel", onPointerUp);
    };
  }, []);

  function beginGesture(mode: ComposeGesture["mode"], event: ReactPointerEvent<HTMLElement>) {
    if (event.button !== 0 || !rect) return;
    gestureRef.current = {
      mode,
      startX: event.clientX,
      startY: event.clientY,
      rect,
    };
    setGesture(mode);
    event.preventDefault();
  }

  function beginMove(event: ReactPointerEvent<HTMLDivElement>) {
    if ((event.target as Element).closest("button, a, input, select, textarea")) return;
    beginGesture("move", event);
  }

  function editorHtml(): string {
    const element = editorRef.current;
    if (!element) return "";
    const html = element.innerHTML.trim();
    return html === "<br>" || html === "<div><br></div>" ? "" : html;
  }

  function editorText(): string {
    return editorRef.current?.innerText.replace(/\u00a0/g, " ").trim() ?? "";
  }

  function outgoing(): OutgoingMail {
    const html = editorHtml();
    const body = editorText();

    return {
      accountId: sender,
      to: to.trim(),
      cc: cc.trim(),
      bcc: bcc.trim(),
      subject,
      body,
      ...(html ? { html } : {}),
      ...(attachments.length ? { attachments: attachments.map((file) => file.path) } : {}),
      ...(draftMessageId ? { draftMessageId } : {}),
    };
  }

  function handleSend() {
    if (busy) return;
    setError(null);

    if (!sender) {
      setError("Connect an account before sending.");
      return;
    }
    if (!to.trim()) {
      setError("Add at least one recipient.");
      return;
    }
    if (!editorText() && attachments.length === 0) {
      setError("Write a message or attach a file.");
      return;
    }

    send.mutate(outgoing(), {
      onSuccess: () => setComposeOpen(false),
      onError: (cause) => setError(cause instanceof Error ? cause.message : String(cause)),
    });
  }

  async function handleSaveDraft() {
    if (busy) return;
    setError(null);
    setNote(null);

    if (!sender) {
      setError("Connect an account before saving a draft.");
      return;
    }

    try {
      const saved = await saveDraft.mutateAsync(outgoing());
      setDraftMessageId(saved.messageId);
      setDirty(false);
      setNote("Draft saved");
    } catch (cause) {
      setError(cause instanceof Error ? cause.message : String(cause));
    }
  }

  function handleDiscard() {
    // A draft that already exists in Gmail is moved to Trash, never destroyed;
    // a message that was never saved simply closes.
    if (draftMessageId && !sender.startsWith("acc_")) {
      messageAction.mutate({ messageIds: [draftMessageId], action: "trash" });
    }
    setComposeOpen(false);
  }

  async function attachFiles() {
    if (pickAttachments.isPending) return;
    setError(null);

    try {
      const files = await pickAttachments.mutateAsync();
      if (!files.length) return;

      setAttachments((old) => {
        const known = new Set(old.map((file) => file.path));
        return [...old, ...files.filter((file) => !known.has(file.path))];
      });
      setDirty(true);
      setNote(null);
    } catch (cause) {
      setError(cause instanceof Error ? cause.message : String(cause));
    }
  }

  function removeAttachment(path: string) {
    setAttachments((old) => old.filter((file) => file.path !== path));
    setDirty(true);
    setNote(null);
  }

  function rememberSelection() {
    const selection = window.getSelection();
    savedRange.current =
      selection && selection.rangeCount > 0 ? selection.getRangeAt(0).cloneRange() : null;
  }

  function restoreSelection() {
    const range = savedRange.current;
    const selection = window.getSelection();

    if (!range) {
      // No remembered caret (the user never clicked into the body): append at
      // the end instead of silently dropping the insert.
      const editor = editorRef.current;
      if (editor && selection) {
        const end = document.createRange();
        end.selectNodeContents(editor);
        end.collapse(false);
        selection.removeAllRanges();
        selection.addRange(end);
      }
      return false;
    }

    selection?.removeAllRanges();
    selection?.addRange(range);
    return true;
  }

  function openLink() {
    rememberSelection();
    setLinkUrl("");
    setEmojiOpen(false);
    setLinkOpen((open) => !open);
  }

  function applyLink() {
    const value = linkUrl.trim();
    if (!value) return;

    const href = /^(https?:|mailto:)/i.test(value) ? value : `https://${value}`;
    editorRef.current?.focus();
    const restored = restoreSelection();
    const selection = window.getSelection();
    const collapsed = !selection || selection.isCollapsed;

    if (!restored || collapsed) {
      document.execCommand(
        "insertHTML",
        false,
        `<a href="${escapeHtml(href)}">${escapeHtml(href)}</a>`,
      );
    } else {
      document.execCommand("createLink", false, href);
    }

    setLinkOpen(false);
    setLinkUrl("");
    setDirty(true);
    setNote(null);
  }

  function openEmoji() {
    rememberSelection();
    setLinkOpen(false);
    setEmojiOpen((open) => !open);
  }

  function insertEmoji(emoji: string) {
    editorRef.current?.focus();
    restoreSelection();
    document.execCommand("insertText", false, emoji);
    setEmojiOpen(false);
    setDirty(true);
    setNote(null);
  }

  function format(command: string) {
    document.execCommand(command, false);
    setDirty(true);
    setNote(null);
  }

  return (
    <Dialog open={composeOpen} onOpenChange={setComposeOpen}>
      <DialogContent
        className={`compose-dialog${rect ? " compose-floating" : ""}${gesture ? " compose-gesture" : ""}`}
        aria-describedby="compose-description"
        style={
          rect
            ? ({
                "--compose-x": `${rect.x}px`,
                "--compose-y": `${rect.y}px`,
                "--compose-width": `${rect.width}px`,
                "--compose-height": `${rect.height}px`,
              } as CSSProperties)
            : undefined
        }
      >
        <div className="compose-heading" onPointerDown={beginMove}>
          <DialogTitle>{composeMode}</DialogTitle>
        </div>
        <DialogDescription id="compose-description" className="sr-only">
          Compose an email
        </DialogDescription>
        <div className="compose-fields">
          <div className="compose-field">
            <label htmlFor="compose-from">From</label>
            <ProviderIcon provider={senderAccount ? providerBrand(senderAccount) : "gmail"} />
            <select id="compose-from" value={sender} onChange={(e) => setSender(e.target.value)}>
              {accounts.map((account) => (
                <option key={account.id} value={account.id}>
                  {account.email}
                </option>
              ))}
            </select>
          </div>
          <div className="compose-field">
            <label htmlFor="compose-to">To</label>
            <input
              id="compose-to"
              type="text"
              dir="auto"
              value={to}
              onChange={(e) => setTo(e.target.value)}
              placeholder="name@example.com"
              autoComplete="off"
              autoFocus
            />
            <Button
              type="button"
              variant="toolbar"
              className="icon-button"
              aria-pressed={ccOpen}
              onClick={() => setCcOpen(!ccOpen)}
            >
              Cc
            </Button>
            <Button
              type="button"
              variant="toolbar"
              className="icon-button"
              aria-pressed={bccOpen}
              onClick={() => setBccOpen(!bccOpen)}
            >
              Bcc
            </Button>
          </div>
          {ccOpen && (
            <div className="compose-field">
              <label htmlFor="compose-cc">Cc</label>
              <input
                id="compose-cc"
                type="text"
                dir="auto"
                value={cc}
                onChange={(e) => setCc(e.target.value)}
                placeholder="name@example.com"
                autoComplete="off"
              />
            </div>
          )}
          {bccOpen && (
            <div className="compose-field">
              <label htmlFor="compose-bcc">Bcc</label>
              <input
                id="compose-bcc"
                type="text"
                dir="auto"
                value={bcc}
                onChange={(e) => setBcc(e.target.value)}
                placeholder="name@example.com"
                autoComplete="off"
              />
            </div>
          )}
          <div className="compose-field">
            <label htmlFor="compose-subject">Subject</label>
            <input
              id="compose-subject"
              type="text"
              dir="auto"
              value={subject}
              onChange={(e) => setSubject(e.target.value)}
              autoComplete="off"
            />
          </div>
        </div>
        <div className="format-toolbar compose-format" role="toolbar" aria-label="Text formatting">
          <IconButton
            label="Bold"
            onMouseDown={(e) => e.preventDefault()}
            onClick={() => format("bold")}
          >
            <Bold />
          </IconButton>
          <IconButton
            label="Italic"
            onMouseDown={(e) => e.preventDefault()}
            onClick={() => format("italic")}
          >
            <Italic />
          </IconButton>
          <IconButton
            label="Underline"
            onMouseDown={(e) => e.preventDefault()}
            onClick={() => format("underline")}
          >
            <Underline />
          </IconButton>
          <IconButton
            label="Strikethrough"
            onMouseDown={(e) => e.preventDefault()}
            onClick={() => format("strikeThrough")}
          >
            <Strikethrough />
          </IconButton>
          <span className="tool-divider" />
          <IconButton
            label="Bulleted list"
            onMouseDown={(e) => e.preventDefault()}
            onClick={() => format("insertUnorderedList")}
          >
            <List />
          </IconButton>
          <IconButton
            label="Numbered list"
            onMouseDown={(e) => e.preventDefault()}
            onClick={() => format("insertOrderedList")}
          >
            <ListOrdered />
          </IconButton>
          <span className="tool-divider" />
          <div className="compose-tool">
            <IconButton
              label="Insert link"
              aria-pressed={linkOpen}
              onMouseDown={(e) => e.preventDefault()}
              onClick={openLink}
            >
              <Link2 />
            </IconButton>
            {linkOpen && (
              <div className="compose-popover link-popover">
                <input
                  autoFocus
                  type="text"
                  value={linkUrl}
                  placeholder="https://example.com"
                  aria-label="Link address"
                  onChange={(e) => setLinkUrl(e.target.value)}
                  onKeyDown={(e) => {
                    if (e.key === "Enter") {
                      e.preventDefault();
                      applyLink();
                    }
                    if (e.key === "Escape") setLinkOpen(false);
                  }}
                />
                <Button type="button" variant="mail" size="sm" onClick={applyLink}>
                  Add
                </Button>
              </div>
            )}
          </div>
          <div className="compose-tool">
            <IconButton
              label="Insert emoji"
              aria-pressed={emojiOpen}
              onMouseDown={(e) => e.preventDefault()}
              onClick={openEmoji}
            >
              <Smile />
            </IconButton>
            {emojiOpen && (
              <div className="compose-popover emoji-popover" role="listbox" aria-label="Emoji">
                {EMOJI.map((emoji) => (
                  <button
                    key={emoji}
                    type="button"
                    className="emoji-choice"
                    onClick={() => insertEmoji(emoji)}
                  >
                    {emoji}
                  </button>
                ))}
              </div>
            )}
          </div>
        </div>
        <div
          ref={editorRef}
          className="compose-editor"
          contentEditable
          suppressContentEditableWarning
          role="textbox"
          aria-multiline="true"
          aria-label="Message body"
          dir="auto"
          data-placeholder="Write your message…"
          onInput={() => {
            setDirty(true);
            setNote(null);
          }}
          onKeyDown={(e) => {
            if ((e.ctrlKey || e.metaKey) && e.key === "Enter") {
              e.preventDefault();
              handleSend();
            }
          }}
        />
        {attachments.length > 0 && (
          <div className="attachment-chips">
            {attachments.map((file) => (
              <span className="attachment-chip" key={file.path}>
                <Paperclip size={11} />
                <strong title={file.name}>{file.name}</strong>
                <span>{formatBytes(file.size)}</span>
                <button
                  type="button"
                  aria-label={`Remove ${file.name}`}
                  onClick={() => removeAttachment(file.path)}
                >
                  <X size={11} />
                </button>
              </span>
            ))}
          </div>
        )}
        {error && (
          <div className="compose-error" role="alert">
            {error}
          </div>
        )}
        <div className="compose-footer">
          <Button
            type="button"
            variant="mail"
            className="compose-send"
            onClick={handleSend}
            disabled={busy}
          >
            {send.isPending ? (
              <Loader2 className="animate-spin" size={14} />
            ) : (
              <ArrowUp size={14} />
            )}
            {send.isPending ? "Sending…" : "Send"}
          </Button>
          <IconButton
            label="Attach files or images"
            onClick={() => void attachFiles()}
            disabled={pickAttachments.isPending}
          >
            <Paperclip />
          </IconButton>
          <span className="compose-status" aria-live="polite">
            {note ?? (dirty ? "Unsaved changes" : "")}
          </span>
          <div className="compose-footer-end">
            <Button
              type="button"
              variant="outline"
              className="compose-save"
              onClick={() => void handleSaveDraft()}
              disabled={busy}
            >
              <Save size={13} />
              {saveDraft.isPending ? "Saving…" : "Save draft"}
            </Button>
            <IconButton label="Discard draft" onClick={handleDiscard}>
              <Trash2 />
            </IconButton>
          </div>
        </div>
        {send.isPending && (
          <div className="compose-sending" role="status" aria-live="assertive">
            <Loader2 className="animate-spin" size={28} />
            <span>Sending message…</span>
          </div>
        )}
        <div
          className="compose-resize"
          aria-hidden="true"
          onPointerDown={(event) => beginGesture("resize", event)}
        />
      </DialogContent>
    </Dialog>
  );
}

function escapeHtml(value: string): string {
  return value
    .replace(/&/g, "&amp;")
    .replace(/</g, "&lt;")
    .replace(/>/g, "&gt;")
    .replace(/"/g, "&quot;");
}

/** Plain text (a reply, a forwarded message, a saved draft) becomes HTML. */
function textToHtml(text: string): string {
  if (!text) return "";

  return text
    .split(/\r?\n/)
    .map((line) => (line ? `<div>${escapeHtml(line)}</div>` : "<div><br></div>"))
    .join("");
}

function formatBytes(size: number): string {
  if (size < 1024) return `${size} B`;
  if (size < 1024 * 1024) return `${Math.round(size / 1024)} KB`;
  return `${(size / (1024 * 1024)).toFixed(1)} MB`;
}
