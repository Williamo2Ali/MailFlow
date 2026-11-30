import {
  Fragment,
  useEffect,
  useRef,
  useState,
  type ChangeEvent,
  type ClipboardEvent as ReactClipboardEvent,
  type CSSProperties,
  type KeyboardEvent as ReactKeyboardEvent,
  type PointerEvent as ReactPointerEvent,
  type ReactNode,
} from "react";
import {
  Bold,
  Check,
  ChevronDown,
  ClipboardPaste,
  Copy,
  EllipsisVertical,
  Italic,
  Link2,
  List,
  ListIndentDecrease,
  ListIndentIncrease,
  ListOrdered,
  Loader2,
  Paperclip,
  Palette,
  Redo2,
  RemoveFormatting,
  Save,
  Scissors,
  Send,
  Smile,
  Strikethrough,
  TextAlignCenter,
  TextAlignEnd,
  TextAlignStart,
  TextQuote,
  TextSelect,
  Trash2,
  Type,
  Underline,
  Undo2,
  User,
  X,
} from "lucide-react";
import { Button } from "@/components/ui/button";
import {
  ContextMenu,
  ContextMenuContent,
  ContextMenuItem,
  ContextMenuSeparator,
  ContextMenuShortcut,
  ContextMenuTrigger,
} from "@/components/ui/context-menu";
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

/**
 * The font menu offered by Gmail, mapped to the family the editor applies and
 * the stack each choice is previewed in.
 */
const FONTS = [
  { label: "Sans Serif", family: "Arial, Helvetica, sans-serif", command: "Arial" },
  { label: "Serif", family: "'Times New Roman', Times, serif", command: "Times New Roman" },
  { label: "Fixed width", family: "'Courier New', Courier, monospace", command: "Courier New" },
  { label: "Wide", family: "'Arial Black', Gadget, sans-serif", command: "Arial Black" },
  { label: "Narrow", family: "'Arial Narrow', Arial, sans-serif", command: "Arial Narrow" },
  { label: "Comic Sans MS", family: "'Comic Sans MS', cursive", command: "Comic Sans MS" },
  { label: "Garamond", family: "Garamond, Georgia, serif", command: "Garamond" },
  { label: "Georgia", family: "Georgia, serif", command: "Georgia" },
  { label: "Tahoma", family: "Tahoma, Geneva, sans-serif", command: "Tahoma" },
  {
    label: "Trebuchet MS",
    family: "'Trebuchet MS', Helvetica, sans-serif",
    command: "Trebuchet MS",
  },
  { label: "Verdana", family: "Verdana, Geneva, sans-serif", command: "Verdana" },
] as const;

/** Gmail's four text sizes, expressed as the browser's legacy 1–7 scale. */
const FONT_SIZES = [
  { label: "Small", size: "2" },
  { label: "Normal", size: "3" },
  { label: "Large", size: "5" },
  { label: "Huge", size: "6" },
] as const;

/** A compact palette; every colour is a fixed hex, so nothing can be injected. */
const TEXT_COLORS = [
  "#000000",
  "#434343",
  "#666666",
  "#999999",
  "#b7b7b7",
  "#d9d9d9",
  "#efefef",
  "#ffffff",
  "#980000",
  "#ff0000",
  "#ff9900",
  "#ffff00",
  "#00ff00",
  "#00ffff",
  "#4a86e8",
  "#0000ff",
  "#9900ff",
  "#ff00ff",
  "#e6b8af",
  "#f4cccc",
  "#fce5cd",
  "#fff2cc",
  "#d9ead3",
  "#d0e0e3",
  "#c9daf8",
  "#cfe2f3",
  "#d9d2e9",
  "#ead1dc",
  "#7f6000",
  "#274e13",
  "#0c343d",
  "#1c4587",
  "#351c75",
  "#741b47",
] as const;

/** Everything the editor's own menu offers, shared by the ⋮ menu and right-click. */
type EditorCommand =
  "undo" | "redo" | "cut" | "copy" | "paste" | "selectAll" | "deselect" | "clear";

type EditorCommandSpec = {
  command: EditorCommand;
  label: string;
  shortcut: string;
  Icon: typeof Undo2;
};

const EDITOR_COMMAND_GROUPS: EditorCommandSpec[][] = [
  [
    { command: "undo", label: "Undo", shortcut: "Ctrl+Z", Icon: Undo2 },
    { command: "redo", label: "Redo", shortcut: "Ctrl+Y", Icon: Redo2 },
  ],
  [
    { command: "cut", label: "Cut", shortcut: "Ctrl+X", Icon: Scissors },
    { command: "copy", label: "Copy", shortcut: "Ctrl+C", Icon: Copy },
    { command: "paste", label: "Paste", shortcut: "Ctrl+V", Icon: ClipboardPaste },
  ],
  [
    { command: "selectAll", label: "Select all", shortcut: "Ctrl+A", Icon: TextSelect },
    { command: "deselect", label: "Deselect", shortcut: "Esc", Icon: X },
  ],
  [{ command: "clear", label: "Clear formatting", shortcut: "", Icon: RemoveFormatting }],
];

/** The compose window is a floating panel the user can drag and resize. */
const COMPOSE_DEFAULT_WIDTH = 680;
const COMPOSE_DEFAULT_HEIGHT = 660;
const COMPOSE_MIN_WIDTH = 380;
const COMPOSE_MIN_HEIGHT = 420;
const COMPOSE_MARGIN = 8;

type ComposeRect = { x: number; y: number; width: number; height: number };
type ComposeTool = "link" | "emoji" | "font" | "size" | "color" | "align" | "commands" | null;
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

/**
 * A recipients row in Gmail's shape: each address is a chip with an avatar and
 * a remove button, while the text still being typed stays in the input.
 *
 * `value` always keeps that in-progress text as its last comma-separated
 * segment, so the parent can read the field at any moment (Send must never
 * depend on a blur having run first to pick up a half-typed address).
 */
function RecipientField({
  id,
  label,
  value,
  onChange,
  placeholder,
  autoFocus,
  trailing,
}: {
  id: string;
  label: string;
  value: string;
  onChange: (value: string) => void;
  placeholder?: string;
  autoFocus?: boolean;
  trailing?: ReactNode;
}) {
  const inputRef = useRef<HTMLInputElement>(null);
  const segments = value.split(/[,;]/);
  const draft = (segments.pop() ?? "").trimStart();
  const chips = segments.map((segment) => segment.trim()).filter(Boolean);

  function write(nextChips: string[], nextDraft: string) {
    const head = nextChips.join(", ");
    onChange(head ? `${head}, ${nextDraft}` : nextDraft);
  }

  /** Turns whatever is typed into chips; a leading name stays with its address. */
  function commit() {
    const tokens = recipientTokens(draft);
    if (!tokens.length) return;
    write([...chips, ...tokens], "");
  }

  function handleChange(event: ChangeEvent<HTMLInputElement>) {
    const text = event.target.value;
    if (!/[,;]/.test(text)) {
      write(chips, text);
      return;
    }

    // A typed or pasted separator commits everything before it at once.
    const parts = text.split(/[,;]/);
    const rest = parts.pop() ?? "";
    write([...chips, ...recipientTokens(parts.join(","))], rest.trimStart());
  }

  function handleKeyDown(event: ReactKeyboardEvent<HTMLInputElement>) {
    if (event.key === "Enter" || event.key === "Tab" || event.key === ",") {
      if (!draft.trim()) return;
      // Tab must still move on to the next field.
      if (event.key !== "Tab") event.preventDefault();
      commit();
      return;
    }

    if (event.key === " ") {
      // A space after a finished address starts the next chip, as in Gmail.
      const complete =
        draft.includes("@") && (!draft.includes("<") || draft.trimEnd().endsWith(">"));
      if (!complete) return;
      event.preventDefault();
      commit();
      return;
    }

    if (event.key === "Backspace" && draft === "" && chips.length) {
      event.preventDefault();
      write(chips.slice(0, -1), "");
    }
  }

  function handlePaste(event: ReactClipboardEvent<HTMLInputElement>) {
    const text = event.clipboardData.getData("text");
    if (!text || !/[,;\n]/.test(text)) return;

    const tokens = recipientTokens(text);
    if (!tokens.length) return;
    event.preventDefault();
    write([...chips, ...tokens], draft);
  }

  return (
    <div className="compose-field compose-recipients">
      <label htmlFor={id}>{label}</label>
      <div
        className="recipient-box"
        onMouseDown={(event) => {
          // Clicking the empty part of the row puts the caret back in the input.
          if (event.target === event.currentTarget) {
            event.preventDefault();
            inputRef.current?.focus();
          }
        }}
      >
        {chips.map((chip, index) => (
          <span className="recipient-chip" key={`${chip}-${index}`} dir="auto">
            <span className="recipient-avatar" aria-hidden="true">
              <User size={11} />
            </span>
            <span className="recipient-name">{chip}</span>
            <button
              type="button"
              className="recipient-remove"
              aria-label={`Remove ${chip}`}
              onClick={(event) => {
                event.stopPropagation();
                write(
                  chips.filter((_, position) => position !== index),
                  draft,
                );
                inputRef.current?.focus();
              }}
            >
              <X size={11} />
            </button>
          </span>
        ))}
        <input
          ref={inputRef}
          id={id}
          className="recipient-input"
          type="text"
          dir="auto"
          value={draft}
          placeholder={chips.length ? "" : placeholder}
          autoComplete="off"
          autoFocus={autoFocus}
          onChange={handleChange}
          onKeyDown={handleKeyDown}
          onPaste={handlePaste}
          onBlur={commit}
        />
      </div>
      {trailing}
    </div>
  );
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
  /** Which formatting popover is open; only one can be open at a time. */
  const [tool, setTool] = useState<ComposeTool>(null);
  const [linkUrl, setLinkUrl] = useState("");
  const [fontLabel, setFontLabel] = useState<string>(FONTS[0].label);
  const [sizeLabel, setSizeLabel] = useState<string>(FONT_SIZES[1].label);
  const [rect, setRect] = useState<ComposeRect | null>(null);
  const [gesture, setGesture] = useState<ComposeGesture["mode"] | null>(null);
  const gestureRef = useRef<ComposeGesture | null>(null);

  const dialogRef = useRef<HTMLDivElement>(null);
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
    setTo(recipientsValue(composeDraft.to));
    setCc(recipientsValue(composeDraft.cc));
    setBcc(recipientsValue(composeDraft.bcc));
    setSubject(composeDraft.subject ?? "");
    setCcOpen(Boolean(composeDraft.cc));
    setBccOpen(Boolean(composeDraft.bcc));
    setAttachments(composeDraft.attachments ? [...composeDraft.attachments] : []);
    setDraftMessageId(composeDraft.draftMessageId ?? null);
    setError(null);
    setNote(null);
    setDirty(false);
    setTool(null);
    setFontLabel(FONTS[0].label);
    setSizeLabel(FONT_SIZES[1].label);
    savedRange.current = null;

    // The editor stays uncontrolled so the caret is never moved by React.
    // A reopened draft brings sanitized HTML, so its formatting survives;
    // plain text (a reply or forward) is turned into paragraphs.
    if (editorRef.current) {
      const html = composeDraft.html?.trim();
      editorRef.current.innerHTML = html ? html : textToHtml(composeDraft.body ?? "");
    }
  }, [composeOpen, composeDraft]);

  // Clicking anywhere outside the formatting tools closes their popovers.
  useEffect(() => {
    if (!tool) return;

    function onPointerDown(event: PointerEvent) {
      const target = event.target;
      if (target instanceof Element && target.closest(".compose-tool, .compose-popover")) return;
      setTool(null);
    }

    window.addEventListener("pointerdown", onPointerDown);
    return () => window.removeEventListener("pointerdown", onPointerDown);
  }, [tool]);

  // Escape closes the open formatting tool, not the whole composer. The
  // listener captures the key first so the dialog never sees it.
  useEffect(() => {
    if (!tool) return;

    function onKeyDown(event: KeyboardEvent) {
      if (event.key !== "Escape") return;
      event.preventDefault();
      event.stopPropagation();
      setTool(null);
    }

    window.addEventListener("keydown", onKeyDown, true);
    return () => window.removeEventListener("keydown", onKeyDown, true);
  }, [tool]);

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
  // window, so the gesture survives leaving the panel. The panel is moved by
  // writing its own custom properties, never through React: a state update per
  // pointer move would re-render the whole composer (toolbar, editor, footer)
  // and make the window feel heavy. React hears about the result once, when
  // the pointer is released.
  useEffect(() => {
    let frame = 0;
    let pending: ComposeRect | null = null;

    function paint() {
      frame = 0;
      const next = pending;
      const element = dialogRef.current;
      if (!next || !element) return;
      element.style.setProperty("--compose-x", `${next.x}px`);
      element.style.setProperty("--compose-y", `${next.y}px`);
      element.style.setProperty("--compose-width", `${next.width}px`);
      element.style.setProperty("--compose-height", `${next.height}px`);
    }

    function onPointerMove(event: PointerEvent) {
      const active = gestureRef.current;
      if (!active) return;

      const dx = event.clientX - active.startX;
      const dy = event.clientY - active.startY;
      const start = active.rect;
      const viewportWidth = window.innerWidth;
      const viewportHeight = window.innerHeight;

      if (active.mode === "move") {
        pending = {
          ...start,
          x: clamp(start.x + dx, COMPOSE_MARGIN, viewportWidth - start.width - COMPOSE_MARGIN),
          y: clamp(start.y + dy, COMPOSE_MARGIN, viewportHeight - start.height - COMPOSE_MARGIN),
        };
      } else {
        // The floor shrinks with the window, so a small screen still leaves a
        // panel that fits instead of one wider than the viewport.
        pending = {
          ...start,
          width: clamp(
            start.width + dx,
            Math.min(COMPOSE_MIN_WIDTH, viewportWidth - COMPOSE_MARGIN * 2),
            viewportWidth - start.x - COMPOSE_MARGIN,
          ),
          height: clamp(
            start.height + dy,
            Math.min(COMPOSE_MIN_HEIGHT, viewportHeight - COMPOSE_MARGIN * 2),
            viewportHeight - start.y - COMPOSE_MARGIN,
          ),
        };
      }

      if (!frame) frame = requestAnimationFrame(paint);
    }

    function onPointerUp() {
      if (!gestureRef.current) return;
      gestureRef.current = null;
      if (frame) {
        cancelAnimationFrame(frame);
        frame = 0;
        paint();
      }
      const final = pending;
      pending = null;
      setGesture(null);
      if (final) setRect(final);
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
    if (event.button !== 0) return;
    const element = dialogRef.current;
    if (!element) return;
    // The measured box is the truth: the panel may have been clamped by the
    // viewport even though the remembered rect is larger.
    const box = element.getBoundingClientRect();
    gestureRef.current = {
      mode,
      startX: event.clientX,
      startY: event.clientY,
      rect: { x: box.x, y: box.y, width: box.width, height: box.height },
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
      to: recipientTokens(to).join(", "),
      cc: recipientTokens(cc).join(", "),
      bcc: recipientTokens(bcc).join(", "),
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
    if (!recipientTokens(to).length) {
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

  function markDirty() {
    setDirty(true);
    setNote(null);
  }

  /** Opens one formatting popover (and remembers the caret it should affect). */
  function toggleTool(next: ComposeTool) {
    rememberSelection();
    setTool((current) => (current === next ? null : next));
  }

  function openLink() {
    setLinkUrl("");
    toggleTool("link");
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

    setTool(null);
    setLinkUrl("");
    markDirty();
  }

  function openEmoji() {
    toggleTool("emoji");
  }

  function insertEmoji(emoji: string) {
    editorRef.current?.focus();
    restoreSelection();
    document.execCommand("insertText", false, emoji);
    setTool(null);
    markDirty();
  }

  function format(command: string) {
    document.execCommand(command, false);
    markDirty();
  }

  /** Applies a command to the remembered selection, then closes the popover. */
  function applyWithSelection(run: () => void) {
    editorRef.current?.focus();
    restoreSelection();
    run();
    setTool(null);
    markDirty();
  }

  function applyFont(font: (typeof FONTS)[number]) {
    applyWithSelection(() => document.execCommand("fontName", false, font.command));
    setFontLabel(font.label);
  }

  function applySize(size: (typeof FONT_SIZES)[number]) {
    applyWithSelection(() => document.execCommand("fontSize", false, size.size));
    setSizeLabel(size.label);
  }

  function applyColor(color: string) {
    applyWithSelection(() => document.execCommand("foreColor", false, color));
  }

  function applyAlign(command: "justifyLeft" | "justifyCenter" | "justifyRight") {
    applyWithSelection(() => document.execCommand(command));
  }

  /** Gmail's quote button toggles a blockquote around the current paragraph. */
  function toggleQuote() {
    editorRef.current?.focus();
    const block = String(document.queryCommandValue("formatBlock") || "").toLowerCase();
    document.execCommand("formatBlock", false, block.includes("blockquote") ? "div" : "blockquote");
    markDirty();
  }

  function clearFormatting() {
    document.execCommand("removeFormat");
    markDirty();
  }

  /**
   * Runs one of the editor's own commands (Cut, Copy, Paste, Select all, …).
   *
   * A menu moves focus out of the message body, so the selection is put back
   * before the command runs. It is left alone when the caret is still inside
   * the editor, which is what a right-click gives us.
   */
  async function runEditorCommand(command: EditorCommand) {
    const editor = editorRef.current;
    if (!editor) return;

    if (command === "selectAll") {
      selectEditorContents(editor);
      return;
    }
    if (command === "deselect") {
      collapseEditorSelection(editor);
      return;
    }

    editor.focus();
    if (!selectionInside(editor)) restoreSelection();

    if (command === "undo" || command === "redo") {
      document.execCommand(command);
      markDirty();
      return;
    }
    if (command === "paste") {
      try {
        const text = await navigator.clipboard.readText();
        if (!text) return;
        document.execCommand("insertText", false, text);
        markDirty();
      } catch {
        // Clipboard reads can be refused; the keyboard shortcut still works.
        setNote("Paste with Ctrl+V — this window cannot read the clipboard.");
      }
      return;
    }
    if (command === "copy") {
      document.execCommand("copy");
      return;
    }

    document.execCommand(command === "clear" ? "removeFormat" : command);
    markDirty();
  }

  return (
    <Dialog open={composeOpen} onOpenChange={setComposeOpen}>
      <DialogContent
        ref={dialogRef}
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
          <RecipientField
            id="compose-to"
            label="To"
            value={to}
            onChange={setTo}
            placeholder="name@example.com"
            autoFocus
            trailing={
              <>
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
              </>
            }
          />
          {ccOpen && (
            <RecipientField
              id="compose-cc"
              label="Cc"
              value={cc}
              onChange={setCc}
              placeholder="name@example.com"
            />
          )}
          {bccOpen && (
            <RecipientField
              id="compose-bcc"
              label="Bcc"
              value={bcc}
              onChange={setBcc}
              placeholder="name@example.com"
            />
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
            label="Undo"
            className="tool-compact"
            onMouseDown={(e) => e.preventDefault()}
            onClick={() => void runEditorCommand("undo")}
          >
            <Undo2 />
          </IconButton>
          <IconButton
            label="Redo"
            className="tool-compact"
            onMouseDown={(e) => e.preventDefault()}
            onClick={() => void runEditorCommand("redo")}
          >
            <Redo2 />
          </IconButton>
          <span className="tool-divider tool-compact" />
          <div className="compose-tool tool-font">
            <button
              type="button"
              className="compose-select"
              aria-haspopup="menu"
              aria-expanded={tool === "font"}
              aria-label="Font"
              onMouseDown={(e) => e.preventDefault()}
              onClick={() => toggleTool("font")}
            >
              <span
                className="compose-select-value"
                style={{ fontFamily: FONTS.find((font) => font.label === fontLabel)?.family }}
              >
                {fontLabel}
              </span>
              <ChevronDown size={11} />
            </button>
            {tool === "font" && (
              <div className="compose-popover font-popover" role="menu" aria-label="Font">
                {FONTS.map((font) => (
                  <button
                    key={font.label}
                    type="button"
                    role="menuitemradio"
                    aria-checked={fontLabel === font.label}
                    className="compose-menu-item"
                    style={{ fontFamily: font.family }}
                    onMouseDown={(e) => e.preventDefault()}
                    onClick={() => applyFont(font)}
                  >
                    <span>{font.label}</span>
                    {fontLabel === font.label && <Check size={13} />}
                  </button>
                ))}
              </div>
            )}
          </div>
          <div className="compose-tool tool-size">
            <button
              type="button"
              className="compose-select compose-size-select"
              aria-haspopup="menu"
              aria-expanded={tool === "size"}
              aria-label="Text size"
              onMouseDown={(e) => e.preventDefault()}
              onClick={() => toggleTool("size")}
            >
              <span className="compose-select-value">{sizeLabel}</span>
              <ChevronDown size={11} />
            </button>
            {tool === "size" && (
              <div className="compose-popover size-popover" role="menu" aria-label="Text size">
                {FONT_SIZES.map((size) => (
                  <button
                    key={size.label}
                    type="button"
                    role="menuitemradio"
                    aria-checked={sizeLabel === size.label}
                    className="compose-menu-item"
                    onMouseDown={(e) => e.preventDefault()}
                    onClick={() => applySize(size)}
                  >
                    <span>{size.label}</span>
                    {sizeLabel === size.label && <Check size={13} />}
                  </button>
                ))}
              </div>
            )}
          </div>
          <span className="tool-divider tool-compact" />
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
            className="tool-secondary"
            onMouseDown={(e) => e.preventDefault()}
            onClick={() => format("strikeThrough")}
          >
            <Strikethrough />
          </IconButton>
          <span className="tool-divider tool-secondary" />
          <div className="compose-tool">
            <IconButton
              label="Text colour"
              className="tool-secondary"
              aria-pressed={tool === "color"}
              onMouseDown={(e) => e.preventDefault()}
              onClick={() => toggleTool("color")}
            >
              <Palette />
            </IconButton>
            {tool === "color" && (
              <div className="compose-popover color-popover" role="menu" aria-label="Text colour">
                {TEXT_COLORS.map((color) => (
                  <button
                    key={color}
                    type="button"
                    role="menuitem"
                    className="color-choice"
                    style={{ background: color }}
                    aria-label={`Text colour ${color}`}
                    onMouseDown={(e) => e.preventDefault()}
                    onClick={() => applyColor(color)}
                  />
                ))}
              </div>
            )}
          </div>
          <div className="compose-tool">
            <IconButton
              label="Insert link"
              className="tool-secondary"
              aria-pressed={tool === "link"}
              onMouseDown={(e) => e.preventDefault()}
              onClick={openLink}
            >
              <Link2 />
            </IconButton>
            {tool === "link" && (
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
                    if (e.key === "Escape") setTool(null);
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
              className="tool-secondary"
              aria-pressed={tool === "emoji"}
              onMouseDown={(e) => e.preventDefault()}
              onClick={openEmoji}
            >
              <Smile />
            </IconButton>
            {tool === "emoji" && (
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
          <span className="tool-divider tool-secondary" />
          <IconButton
            label="Bulleted list"
            className="tool-secondary"
            onMouseDown={(e) => e.preventDefault()}
            onClick={() => format("insertUnorderedList")}
          >
            <List />
          </IconButton>
          <IconButton
            label="Numbered list"
            className="tool-secondary"
            onMouseDown={(e) => e.preventDefault()}
            onClick={() => format("insertOrderedList")}
          >
            <ListOrdered />
          </IconButton>
          <IconButton
            label="Quote"
            className="tool-secondary"
            onMouseDown={(e) => e.preventDefault()}
            onClick={toggleQuote}
          >
            <TextQuote />
          </IconButton>
          <span className="tool-divider" />
          <div className="compose-tool">
            <IconButton
              label="More options"
              aria-haspopup="menu"
              aria-expanded={tool === "commands"}
              onMouseDown={(e) => e.preventDefault()}
              onClick={() => toggleTool("commands")}
            >
              <EllipsisVertical />
            </IconButton>
            {tool === "commands" && (
              <div
                className="compose-popover compose-popover-end compose-commands"
                role="menu"
                aria-label="More options"
              >
                <div className="compose-menu-label">Formatting</div>
                <div className="compose-menu-row">
                  <select
                    className="compose-menu-select"
                    aria-label="Font"
                    value={fontLabel}
                    onChange={(event) => {
                      const font = FONTS.find((entry) => entry.label === event.target.value);
                      if (font) applyFont(font);
                    }}
                  >
                    {FONTS.map((font) => (
                      <option key={font.label} value={font.label}>
                        {font.label}
                      </option>
                    ))}
                  </select>
                  <select
                    className="compose-menu-select"
                    aria-label="Text size"
                    value={sizeLabel}
                    onChange={(event) => {
                      const size = FONT_SIZES.find((entry) => entry.label === event.target.value);
                      if (size) applySize(size);
                    }}
                  >
                    {FONT_SIZES.map((size) => (
                      <option key={size.label} value={size.label}>
                        {size.label}
                      </option>
                    ))}
                  </select>
                </div>
                <div className="compose-menu-row">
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
                  <IconButton
                    label="Insert link"
                    onMouseDown={(e) => e.preventDefault()}
                    onClick={openLink}
                  >
                    <Link2 />
                  </IconButton>
                  <IconButton
                    label="Insert emoji"
                    onMouseDown={(e) => e.preventDefault()}
                    onClick={openEmoji}
                  >
                    <Smile />
                  </IconButton>
                </div>
                <div className="compose-menu-row">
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
                  <IconButton
                    label="Quote"
                    onMouseDown={(e) => e.preventDefault()}
                    onClick={toggleQuote}
                  >
                    <TextQuote />
                  </IconButton>
                  <IconButton
                    label="Align left"
                    onMouseDown={(e) => e.preventDefault()}
                    onClick={() => applyAlign("justifyLeft")}
                  >
                    <TextAlignStart />
                  </IconButton>
                  <IconButton
                    label="Align centre"
                    onMouseDown={(e) => e.preventDefault()}
                    onClick={() => applyAlign("justifyCenter")}
                  >
                    <TextAlignCenter />
                  </IconButton>
                  <IconButton
                    label="Align right"
                    onMouseDown={(e) => e.preventDefault()}
                    onClick={() => applyAlign("justifyRight")}
                  >
                    <TextAlignEnd />
                  </IconButton>
                </div>
                <div className="compose-menu-row">
                  <IconButton
                    label="Decrease indent"
                    onMouseDown={(e) => e.preventDefault()}
                    onClick={() => applyWithSelection(() => document.execCommand("outdent"))}
                  >
                    <ListIndentDecrease />
                  </IconButton>
                  <IconButton
                    label="Increase indent"
                    onMouseDown={(e) => e.preventDefault()}
                    onClick={() => applyWithSelection(() => document.execCommand("indent"))}
                  >
                    <ListIndentIncrease />
                  </IconButton>
                  <IconButton
                    label="Clear formatting"
                    onMouseDown={(e) => e.preventDefault()}
                    onClick={clearFormatting}
                  >
                    <RemoveFormatting />
                  </IconButton>
                </div>
                <div className="compose-menu-label">Text colour</div>
                <div className="compose-menu-colors">
                  {TEXT_COLORS.map((color) => (
                    <button
                      key={color}
                      type="button"
                      role="menuitem"
                      className="color-choice"
                      style={{ background: color }}
                      aria-label={`Text colour ${color}`}
                      onMouseDown={(e) => e.preventDefault()}
                      onClick={() => applyColor(color)}
                    />
                  ))}
                </div>
                <div className="compose-menu-sep" />
                {EDITOR_COMMAND_GROUPS.slice(0, 1).map((group, index) => (
                  <Fragment key={group[0]?.command ?? index}>
                    {index > 0 && <div className="compose-menu-sep" />}
                    {group.map(({ command, label, shortcut, Icon }) => (
                      <button
                        key={command}
                        type="button"
                        role="menuitem"
                        className="compose-menu-item"
                        onMouseDown={(e) => e.preventDefault()}
                        onClick={() => {
                          void runEditorCommand(command);
                          if (command !== "copy" && command !== "selectAll") setTool(null);
                        }}
                      >
                        <Icon size={14} />
                        <span>{label}</span>
                        {shortcut && <kbd>{shortcut}</kbd>}
                      </button>
                    ))}
                  </Fragment>
                ))}
              </div>
            )}
          </div>
        </div>
        <ContextMenu>
          <ContextMenuTrigger asChild>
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
              onContextMenu={() => rememberSelection()}
              onKeyDown={(e) => {
                if ((e.ctrlKey || e.metaKey) && e.key === "Enter") {
                  e.preventDefault();
                  handleSend();
                }
              }}
            />
          </ContextMenuTrigger>
          <ContextMenuContent className="compose-context-menu">
            {EDITOR_COMMAND_GROUPS.map((group, index) => (
              <Fragment key={group[0]?.command ?? index}>
                {index > 0 && <ContextMenuSeparator />}
                {group.map(({ command, label, shortcut, Icon }) => (
                  <ContextMenuItem
                    key={command}
                    className="compose-context-item"
                    onSelect={() => void runEditorCommand(command)}
                  >
                    <Icon size={14} />
                    <span>{label}</span>
                    {shortcut && <ContextMenuShortcut>{shortcut}</ContextMenuShortcut>}
                  </ContextMenuItem>
                ))}
              </Fragment>
            ))}
          </ContextMenuContent>
        </ContextMenu>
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
            {send.isPending ? <Loader2 className="animate-spin" size={14} /> : <Send size={14} />}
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

/** Splits a recipients string into the addresses it holds. */
function recipientTokens(value: string): string[] {
  return value.split(/[,;\n]+/).flatMap((part) => {
    const trimmed = part.trim();
    if (!trimmed) return [];
    const words = trimmed.split(/\s+/);
    // A space-separated list typed or pasted into one field holds several
    // addresses, but "Sara Ali <sara@example.com>" stays one token.
    if (words.length > 1 && words.every((word) => word.includes("@"))) return words;
    return [trimmed];
  });
}

/** The field form of an address list: every address is a chip, and the empty
 *  last segment is the input's own text. */
function recipientsValue(value: string | undefined): string {
  const tokens = recipientTokens(value ?? "");
  return tokens.length ? `${tokens.join(", ")}, ` : "";
}

/** True when the current selection still belongs to the message body. */
function selectionInside(editor: HTMLElement): boolean {
  const selection = window.getSelection();
  if (!selection || selection.rangeCount === 0) return false;
  return editor.contains(selection.getRangeAt(0).commonAncestorContainer);
}

/** Selects the whole message body, never the subject or the recipients. */
function selectEditorContents(editor: HTMLElement) {
  editor.focus();
  const range = document.createRange();
  range.selectNodeContents(editor);
  const selection = window.getSelection();
  selection?.removeAllRanges();
  selection?.addRange(range);
}

/** Drops the selection and leaves a caret at the end of the body. */
function collapseEditorSelection(editor: HTMLElement) {
  editor.focus();
  const range = document.createRange();
  range.selectNodeContents(editor);
  range.collapse(false);
  const selection = window.getSelection();
  selection?.removeAllRanges();
  selection?.addRange(range);
}

function formatBytes(size: number): string {
  if (size < 1024) return `${size} B`;
  if (size < 1024 * 1024) return `${Math.round(size / 1024)} KB`;
  return `${(size / (1024 * 1024)).toFixed(1)} MB`;
}
