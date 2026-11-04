import type { MTextEdit, StateDelta } from "@bidcad/engine-client";
import { type KeyboardEvent, useEffect, useLayoutEffect, useRef, useState } from "react";
import { useCursorState, useEngineSession, useEngineState } from "../../engine/index.ts";
import { useI18n } from "../../i18n/index.ts";
import { worldToScreen } from "./view.ts";

/** How long the editor waits after typing before it hands its text to the engine as the draft. */
export const MTEXT_DRAFT_MS = 250;
/** Smallest and largest character size the editor shows (CSS pixels), whatever the zoom. */
const MIN_FONT_PX = 12;
const MAX_FONT_PX = 96;
/** Width of an editor for text that does not wrap, and the narrowest editor. */
const FREE_WIDTH_PX = 240;
const MIN_WIDTH_PX = 80;

/** MTEXT contents as the editor's plain text (paragraph codes become line breaks). */
export function contentsToText(contents: string): string {
  return contents.replace(/\\P/g, "\n");
}

/** The editor's text as the engine takes it (line breaks; the engine turns them into paragraphs). */
export function editorText(el: HTMLElement): string {
  // innerText, not textContent: the line breaks Enter makes in a contenteditable are elements, not text.
  // biome-ignore lint/performance/useDomNodeTextContent: the paragraphs are what this reads
  return (el.innerText ?? el.textContent ?? "").replace(/\r\n?/g, "\n").replace(/\n$/, "");
}

/**
 * The in-place MTEXT editor: after the two corners of MTEXT the text is typed in a box over the drawing,
 * where it will be, instead of at the command line. The engine says where the box is (`mtextEdit` in the
 * state delta); the editor keeps the engine's draft current while typing, OK (or Ctrl+Enter) creates the
 * text as the command's one undo step, Cancel (or Esc) ends MTEXT without it. Enter starts a new paragraph.
 * Typing the text at the command line keeps working too.
 */
export function MTextEditor() {
  const { t } = useI18n();
  const session = useEngineSession();
  const status = useEngineState((s) => s.status);
  const view = useCursorState((s) => s.view);
  const [edit, setEdit] = useState<MTextEdit | null>(null);
  const box = useRef<HTMLDivElement | null>(null);
  const timer = useRef<ReturnType<typeof setTimeout> | null>(null);
  const open = edit !== null;

  // The engine's deltas say when the editor opens, changes and closes (the subscription is the external
  // system synchronized here; a restarted engine is a new one).
  useEffect(() => {
    const engine = status === "ready" ? session.engine : null;
    if (engine === null) {
      setEdit(null);
      return;
    }
    return engine.onDelta((d: StateDelta) => {
      if (d.mtextEdit !== undefined) setEdit(d.mtextEdit);
    });
  }, [session, status]);

  // A new editor starts with the engine's text and takes the keyboard. Only when it opens: later deltas
  // carry the draft the editor sent itself, which must not reset the caret.
  const opened = useRef<MTextEdit | null>(null);
  opened.current = edit;
  const placed = view !== null;
  useLayoutEffect(() => {
    const el = box.current;
    if (!open || !placed || el === null) return;
    el.textContent = contentsToText(opened.current?.contents ?? "");
    el.focus();
    const range = document.createRange();
    range.selectNodeContents(el);
    range.collapse(false);
    const sel = window.getSelection();
    sel?.removeAllRanges();
    sel?.addRange(range);
  }, [open, placed]);

  useEffect(
    () => () => {
      if (timer.current !== null) clearTimeout(timer.current);
    },
    [],
  );

  if (edit === null || view === null) return null;

  const stopDraft = () => {
    if (timer.current !== null) clearTimeout(timer.current);
    timer.current = null;
  };
  const commit = () => {
    stopDraft();
    const el = box.current;
    const contents = el === null ? undefined : editorText(el);
    setEdit(null);
    void session.call("mtext.commit", contents === undefined ? {} : { contents }).catch(() => undefined);
  };
  const cancel = () => {
    stopDraft();
    setEdit(null);
    void session.call("mtext.cancel").catch(() => undefined);
  };
  const onInput = () => {
    stopDraft();
    timer.current = setTimeout(() => {
      timer.current = null;
      const el = box.current;
      if (el !== null) void session.call("mtext.update", { contents: editorText(el) }).catch(() => undefined);
    }, MTEXT_DRAFT_MS);
  };
  const onKeyDown = (e: KeyboardEvent<HTMLDivElement>) => {
    if (e.key === "Escape") {
      e.preventDefault();
      e.stopPropagation();
      cancel();
    } else if (e.key === "Enter" && (e.ctrlKey || e.metaKey)) {
      e.preventDefault();
      e.stopPropagation();
      commit();
    }
  };

  const px = view.pixelSize > 0 ? view.pixelSize : 1;
  const at = worldToScreen(view, edit.at);
  const fontPx = Math.min(MAX_FONT_PX, Math.max(MIN_FONT_PX, edit.textHeight / px));
  const width = edit.width > 0 ? Math.max(MIN_WIDTH_PX, edit.width / px) : FREE_WIDTH_PX;
  // The attachment point (1 top left … 9 bottom right) is where the box is anchored.
  const index = Math.min(9, Math.max(1, edit.attachment)) - 1;
  const col = index % 3;
  const row = Math.floor(index / 3);
  const origin = `${col * 50}% ${row * 50}%`;
  return (
    <div
      data-testid="mtext-editor"
      className="pointer-events-auto absolute z-(--bc-z-overlay) flex flex-col gap-1"
      style={{
        left: at.x,
        top: at.y,
        width,
        transform: `translate(${-col * 50}%, ${-row * 50}%) rotate(${-edit.rotation}deg)`,
        transformOrigin: origin,
      }}
    >
      {/* biome-ignore lint/a11y/useSemanticElements: a rich text box (paragraphs) is a contenteditable */}
      <div
        ref={box}
        role="textbox"
        tabIndex={0}
        aria-multiline="true"
        aria-label={t("Multiline text")}
        contentEditable="true"
        suppressContentEditableWarning
        spellCheck={false}
        className="min-h-[1.4em] whitespace-pre-wrap break-words rounded-sm border border-(--bc-selection) bg-chrome-alt/80 px-1 text-text outline-none focus-visible:ring-1 focus-visible:ring-(--bc-selection)"
        style={{ fontSize: fontPx, lineHeight: 1.25 }}
        onInput={onInput}
        onKeyDown={onKeyDown}
      />
      <div className="flex items-center gap-1 text-xs">
        <button
          type="button"
          className="cursor-pointer rounded-sm border border-field-border bg-accent px-2 py-0.5 text-text-on-accent"
          onClick={commit}
        >
          {t("OK")}
        </button>
        <button
          type="button"
          className="cursor-pointer rounded-sm border border-field-border bg-chrome-alt px-2 py-0.5 text-text"
          onClick={cancel}
        >
          {t("Cancel")}
        </button>
        <span className="text-text-dim">{t("Ctrl+Enter to finish, Esc to cancel")}</span>
      </div>
    </div>
  );
}
