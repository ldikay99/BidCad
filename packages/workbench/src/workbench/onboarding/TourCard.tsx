import { IconButton, useFloatingPosition, usePortalContainer, visibleViewport } from "@bidcad/ui-kit";
import { type ReactNode, useEffect, useLayoutEffect, useRef } from "react";
import { createPortal } from "react-dom";
import { useI18n } from "../../i18n/index.ts";

export interface TourCardProps {
  /** Names the card for assistive technology and is its heading. */
  title: string;
  /** Small line above the title ("Step 2 of 7"). */
  eyebrow?: string | undefined;
  /** The control the card points at; without one the card sits at the bottom of the screen. */
  anchor: HTMLElement | null;
  /**
   * Where to put the card when it must keep clear of the anchor's surroundings (the command line, which the
   * person types into): the card is placed beside this element instead of the anchor, which is still ringed.
   */
  around?: HTMLElement | null | undefined;
  /** Bumps when `anchor` is a different element, so the card measures it again. */
  anchorKey: number;
  /** Ring the anchor so the eye finds it. */
  highlight?: boolean;
  /** Called by the close button and Esc. */
  onClose: () => void;
  testId: string;
  children: ReactNode;
  /** Buttons of the card (always at its end). */
  actions?: ReactNode;
}

/**
 * An own anchored card, not a modal: it never takes focus, never covers the canvas more than its own size
 * and never leaves the visible viewport (`useFloatingPosition`, the same placement the tooltips use). It
 * lives in the workbench's overlay container, above the dialogs (so it stays readable while one is open)
 * but below tooltips, and it takes pointer events only on itself.
 */
export function TourCard({
  title,
  eyebrow,
  anchor,
  around = null,
  anchorKey,
  highlight = true,
  onClose,
  testId,
  children,
  actions,
}: TourCardProps) {
  const container = usePortalContainer();
  const { t } = useI18n();
  const content = (
    <>
      {anchor !== null && highlight ? <Ring anchor={anchor} /> : null}
      <Floating
        key={`${anchorKey}:${anchor === null ? "free" : "anchored"}`}
        anchor={anchor}
        around={around}
        title={title}
        testId={testId}
        onClose={onClose}
        closeLabel={t("Close tour")}
        eyebrow={eyebrow}
        actions={actions}
      >
        {children}
      </Floating>
    </>
  );
  return createPortal(content, container ?? document.body);
}

interface FloatingProps {
  anchor: HTMLElement | null;
  around: HTMLElement | null;
  title: string;
  eyebrow: string | undefined;
  testId: string;
  onClose: () => void;
  closeLabel: string;
  actions: ReactNode;
  children: ReactNode;
}

const Z_INDEX = "calc(var(--bc-z-tooltip) - 5)";

function Floating({
  anchor,
  around,
  title,
  eyebrow,
  testId,
  onClose,
  closeLabel,
  actions,
  children,
}: FloatingProps) {
  const box = useRef<HTMLDivElement | null>(null);
  // The card is remounted for another element (see `key` in TourCard), so the anchor never changes here.
  const placeAround = around ?? anchor;
  const anchorRef = useRef<Element | null>(placeAround);
  // Below the middle of the screen the card opens upwards (bottom bar, status bar, command line).
  const lower =
    placeAround !== null && placeAround.getBoundingClientRect().top > visibleViewport().height / 2;
  useFloatingPosition({
    open: anchor !== null,
    anchor: anchorRef,
    floating: box,
    side: lower ? "top" : "bottom",
    align: "center",
    offset: 12,
    padding: 8,
  });

  return (
    <div
      ref={box}
      role="dialog"
      aria-modal="false"
      aria-label={title}
      data-testid={testId}
      data-anchored={anchor === null ? "false" : "true"}
      style={{ zIndex: Z_INDEX, pointerEvents: "auto" }}
      className={
        anchor === null
          ? "fixed inset-x-2 bottom-[calc(var(--bc-bar-height)*3)] mx-auto flex w-[min(340px,calc(100vw-16px))] flex-col gap-2 overflow-auto rounded-bc border border-accent bg-chrome-alt p-3 text-ui text-text shadow-lg"
          : "fixed top-0 left-0 flex w-[min(340px,calc(100vw-16px))] flex-col gap-2 overflow-auto rounded-bc border border-accent bg-chrome-alt p-3 text-ui text-text shadow-lg"
      }
    >
      <div className="flex items-start gap-2">
        <div className="min-w-0 flex-1">
          {eyebrow === undefined ? null : <p className="text-xs text-text-dim">{eyebrow}</p>}
          <h2 className="m-0 text-base font-semibold">{title}</h2>
        </div>
        <IconButton icon="close" label={closeLabel} iconSize={14} onClick={onClose} />
      </div>
      {children}
      {actions === undefined ? null : <div className="flex flex-wrap items-center gap-2">{actions}</div>}
    </div>
  );
}

/** A ring drawn over the control, following it while the layout changes. It never takes pointer events. */
function Ring({ anchor }: { anchor: HTMLElement }) {
  const ring = useRef<HTMLDivElement | null>(null);
  useLayoutEffect(() => {
    const element = ring.current;
    if (element === null) return undefined;
    const place = () => {
      const rect = anchor.getBoundingClientRect();
      element.style.transform = `translate(${Math.round(rect.left - 3)}px, ${Math.round(rect.top - 3)}px)`;
      element.style.width = `${Math.round(rect.width + 6)}px`;
      element.style.height = `${Math.round(rect.height + 6)}px`;
    };
    place();
    window.addEventListener("resize", place);
    window.addEventListener("scroll", place, true);
    const observer = typeof ResizeObserver === "undefined" ? null : new ResizeObserver(place);
    observer?.observe(anchor);
    // Layout can move a control without resizing it (a drawer sliding in); a slow poll catches that.
    const poll = setInterval(place, 300);
    return () => {
      window.removeEventListener("resize", place);
      window.removeEventListener("scroll", place, true);
      observer?.disconnect();
      clearInterval(poll);
    };
  }, [anchor]);
  return (
    <div
      ref={ring}
      aria-hidden="true"
      data-testid="tour-ring"
      style={{ zIndex: Z_INDEX, pointerEvents: "none" }}
      className="fixed top-0 left-0 rounded-bc outline-2 outline-accent outline-offset-0 motion-safe:animate-pulse"
    />
  );
}

/**
 * Esc closes the card, but only when nothing else is about to use it: a running command (Esc cancels it),
 * text in the command line (Esc clears it) or an open menu, dialog, drawer or list (Esc closes that). It
 * listens first (capture), before the canvas or the command line handle the key, and leaves the key alone so
 * the rest of the workbench still sees it.
 */
export function useEscapeToClose(active: boolean, onClose: () => void, busy: () => boolean): void {
  const latest = useRef({ onClose, busy });
  useEffect(() => {
    latest.current = { onClose, busy };
  });
  useEffect(() => {
    if (!active) return undefined;
    const handle = (event: KeyboardEvent) => {
      if (event.key !== "Escape" || event.defaultPrevented) return;
      if (latest.current.busy() || overlayOpen()) return;
      latest.current.onClose();
    };
    document.addEventListener("keydown", handle, true);
    return () => document.removeEventListener("keydown", handle, true);
  }, [active]);
}

/** A menu, dialog, drawer, popover or list is open (the tour's own card is not one of them). */
function overlayOpen(): boolean {
  return (
    document.querySelector(
      '[role="menu"], [role="listbox"], [role="dialog"][data-state="open"], [data-radix-popper-content-wrapper]',
    ) !== null
  );
}
