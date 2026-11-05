import { Button, cx } from "@bidcad/ui-kit";
import { createContext, useContext, useEffect, useState } from "react";
import { useStore } from "zustand";
import { useEngineSession, useEngineState } from "../../engine/index.ts";
import { useI18n } from "../../i18n/index.ts";
import { useOnboarding } from "./OnboardingProvider.tsx";
import { type Scope, scopeOf } from "./scope.ts";
import {
  type Anchor,
  buildSteps,
  byLabel,
  byText,
  isDone,
  type Progress,
  STEP_COUNT,
  type Step,
} from "./steps.ts";
import { TourCard, useEscapeToClose } from "./TourCard.tsx";
import { useProgress } from "./useProgress.ts";

/** How long a finished step shows as done before the next one comes (long enough to see, short enough to feel quick). */
const ADVANCE_MS = 600;
/** How often the card looks for its control again (a drawer opens, a panel mounts, the layout changes). */
const FIND_MS = 250;

/**
 * The cards of the tour: the first-run offer, the card of the current step and the closing card. A separate
 * chunk, loaded the first time one of them shows, so the people who never take the tour never download it.
 */
export function TourCards({ root }: { root: Scope }) {
  const { store } = useOnboarding();
  const mode = useStore(store, (s) => s.mode);
  return (
    <SearchRoot value={root}>
      {mode === "offer" ? (
        <OfferCard />
      ) : mode === "running" ? (
        <StepCard />
      ) : mode === "finish" ? (
        <FinishCard />
      ) : null}
    </SearchRoot>
  );
}

/** Where the cards look for the control they point at: the workbench they belong to. */
const SearchRootContext = createContext<Scope | null>(null);
const SearchRoot = SearchRootContext.Provider;

function useSearchRoot(): Scope {
  return useContext(SearchRootContext) ?? scopeOf(document);
}

/** The first visible anchor of a list, and which one it was. */
function resolve(anchors: readonly Anchor[], root: Scope): { element: HTMLElement | null; body: string } {
  for (const anchor of anchors) {
    const element = anchor.find(root);
    if (element !== null) return { element, body: anchor.body };
  }
  return { element: null, body: anchors[anchors.length - 1]?.body ?? "" };
}

interface Found {
  element: HTMLElement | null;
  /** The command line's panel when the control is in or below it: the card stays above it (see TourCard). */
  around: HTMLElement | null;
  body: string;
  /** Changes with the element, so the card measures again. */
  key: number;
  /** A dialog, sheet, menu or popover of the person's own is open: the card steps aside until it closes. */
  covered: boolean;
}

/**
 * Something the person opened to do the step (the colour picker, the Save As dialog, a menu) is on screen.
 * The workbench's drawers are not counted: the card points at the controls inside them.
 */
function otherOverlayOpen(): boolean {
  return (
    document.querySelector(
      '[role="menu"], [role="dialog"][data-state="open"]:not(.bc-drawer), [data-radix-popper-content-wrapper]',
    ) !== null
  );
}

/**
 * The command line's panel when the control is in it or below it (the status bar, the bottom bar): the card
 * goes above the panel instead of over it, because the tour asks the person to type there.
 */
function keepClearOfCommandLine(element: HTMLElement | null, root: Scope): HTMLElement | null {
  if (element === null) return null;
  const panel = root.queryAll('[data-bc-context="commandLine"]')[0];
  if (panel === undefined) return null;
  return panel.contains(element) || element.getBoundingClientRect().top >= panel.getBoundingClientRect().top
    ? panel
    : null;
}

/** Looks for a step's control now and on a slow interval; the card follows whichever anchor is on screen. */
function useFound(anchors: readonly Anchor[]): Found {
  const root = useSearchRoot();
  const [found, setFound] = useState<Found>({
    element: null,
    around: null,
    body: anchors[anchors.length - 1]?.body ?? "",
    key: 0,
    covered: false,
  });
  // biome-ignore lint/correctness/useExhaustiveDependencies: `anchors` is rebuilt every render; its content only changes with the language.
  useEffect(() => {
    const look = () => {
      const next = resolve(anchors, root);
      const around = keepClearOfCommandLine(next.element, root);
      const covered = otherOverlayOpen();
      setFound((prev) =>
        prev.element === next.element &&
        prev.body === next.body &&
        prev.around === around &&
        prev.covered === covered
          ? prev
          : { ...next, around, covered, key: prev.element === next.element ? prev.key : prev.key + 1 },
      );
    };
    look();
    const timer = setInterval(look, FIND_MS);
    return () => clearInterval(timer);
  }, [root, anchors[0]?.body]);
  return found;
}

function StepCard() {
  const { t } = useI18n();
  const { store } = useOnboarding();
  const step = useStore(store, (s) => s.step);
  const current = buildSteps(t)[Math.min(step, STEP_COUNT - 1)];
  return current === undefined ? null : <StepCardFor step={step} current={current} />;
}

function StepCardFor({ step, current }: { step: number; current: Step }) {
  const { t } = useI18n();
  const { store } = useOnboarding();
  const session = useEngineSession();
  const progress = useProgress();
  const found = useFound(current.anchors);

  // What the engine showed when this step began: "done" means something changed since then.
  const [start, setStart] = useState<{ step: number; doc: string | null; at: Progress } | null>(null);
  // biome-ignore lint/correctness/useExhaustiveDependencies: only a new step or a new drawing (another tab) starts measuring again.
  useEffect(() => {
    setStart({ step, doc: progress.docUid, at: progress });
  }, [step, progress.docUid]);
  const measured = start !== null && start.step === step && start.doc === progress.docUid ? start.at : null;
  const reached = measured !== null && isDone(current.id, progress, measured);
  // Once reached a step stays done: a dialog opened and cancelled at once (Save As) still counts.
  const [doneStep, setDoneStep] = useState<number | null>(null);
  // biome-ignore lint/correctness/useExhaustiveDependencies: a step shown again (Back) starts undone.
  useEffect(() => {
    setDoneStep(null);
  }, [step]);
  useEffect(() => {
    if (reached) setDoneStep(step);
  }, [reached, step]);
  const done = doneStep === step;

  const goTo = (to: number) => store.getState().goTo(to);
  useEffect(() => {
    if (!done) return undefined;
    const timer = setTimeout(() => store.getState().goTo(step + 1), ADVANCE_MS);
    return () => clearTimeout(timer);
  }, [done, step, store]);

  const close = () => store.getState().close();
  useEscapeToClose(
    true,
    close,
    () => session.store.getState().running !== null || session.commandLine?.hasText() === true,
  );

  if (found.covered) return null;
  return (
    <TourCard
      title={current.title}
      eyebrow={t("Your first drawing, step {n} of {total}", {
        n: String(step + 1),
        total: String(STEP_COUNT),
      })}
      anchor={found.element}
      around={found.around}
      anchorKey={found.key}
      onClose={close}
      testId="tour-card"
      actions={
        <>
          <Button size="md" disabled={step === 0} onClick={() => goTo(step - 1)}>
            {t("Back")}
          </Button>
          <Button size="md" onClick={() => goTo(step + 1)}>
            {step === STEP_COUNT - 1 ? t("Finish") : t("Skip step")}
          </Button>
        </>
      }
    >
      <p className="m-0" data-testid="tour-body" aria-live="polite">
        {found.body}
      </p>
      <p data-testid="tour-done" className={done ? "m-0 text-success" : "sr-only"} role="status">
        {done ? t("Done!") : ""}
      </p>
      <StepDots step={step} />
    </TourCard>
  );
}

/** Seven dots: done, current, still to do. */
function StepDots({ step }: { step: number }) {
  return (
    <div aria-hidden="true" className="flex gap-1">
      {Array.from({ length: STEP_COUNT }, (_, i) => (
        <span
          // biome-ignore lint/suspicious/noArrayIndexKey: the dots are positions, not data.
          key={i}
          className={cx(
            "h-1 flex-1 rounded-full",
            i < step ? "bg-accent" : i === step ? "bg-accent-hover" : "bg-panel-border",
          )}
        />
      ))}
    </div>
  );
}

/** Where the first-run offer points: the Help menu, or the Menu button where the menu bar is folded. */
function useHelpAnchor(): { element: HTMLElement | null; key: number } {
  const { t } = useI18n();
  const root = useSearchRoot();
  const [state, setState] = useState<{ element: HTMLElement | null; key: number }>({ element: null, key: 0 });
  // biome-ignore lint/correctness/useExhaustiveDependencies: looks again on a slow interval, `t` only changes with the language.
  useEffect(() => {
    const look = () => {
      const element = byText(root, t("Help"), '[role="menuitem"]') ?? byLabel(root, t("Menu"));
      setState((prev) => (prev.element === element ? prev : { element, key: prev.key + 1 }));
    };
    look();
    const timer = setInterval(look, FIND_MS);
    return () => clearInterval(timer);
  }, [root]);
  return state;
}

function OfferCard() {
  const { t } = useI18n();
  const { store, startTour } = useOnboarding();
  const anchor = useHelpAnchor();
  const close = () => store.getState().close();
  useEscapeToClose(true, close, () => false);
  return (
    <TourCard
      title={t("New to BidCad?")}
      anchor={anchor.element}
      anchorKey={anchor.key}
      highlight={false}
      onClose={close}
      testId="tour-offer"
      actions={
        <>
          <Button variant="primary" onClick={() => void startTour({ restart: true })}>
            {t("Start the tour")}
          </Button>
          <Button onClick={close}>{t("Not now")}</Button>
        </>
      }
    >
      <p className="m-0">
        {t(
          "Take a short tour: draw a line, snap, change a colour, add a layer, undo and save. You can come back to it any time from Help, Getting Started.",
        )}
      </p>
    </TourCard>
  );
}

function FinishCard() {
  const { t } = useI18n();
  const { store } = useOnboarding();
  const dialogOpen = useEngineState((s) => s.dialog !== null);
  const close = () => store.getState().close();
  useEscapeToClose(true, close, () => false);
  // The Save As dialog the last step opened is modal: the card waits for it to close.
  if (dialogOpen) return null;
  return (
    <TourCard
      title={t("You are ready")}
      anchor={null}
      anchorKey={0}
      onClose={close}
      testId="tour-finish"
      actions={
        <Button variant="primary" onClick={close}>
          {t("Done")}
        </Button>
      }
    >
      <p className="m-0">
        {t(
          "That is the whole loop: draw, snap, colour, layer, undo, save. Press F1 for the list of commands, or open a sample drawing from Help, Getting Started.",
        )}
      </p>
    </TourCard>
  );
}
