// What the last import brought: beside the drawing, not over it, so that each doubt can be looked at and the
// scale corrected on the drawing itself.
import { Button, cx, IconButton, Input, usePortalContainer } from "@bidcad/ui-kit";
import { type FormEvent, useId, useState } from "react";
import { createPortal } from "react-dom";
import { useEngineSession } from "../../engine/index.ts";
import { useI18n } from "../../i18n/index.ts";
import { type PickedPoint, usePick } from "../dialogs/common/pick.tsx";
import type { PdfConverted, PdfDoubt, PdfImported } from "./contract.ts";
import { dismissReport } from "./open.ts";
import { doubtWords, errorWords } from "./said.ts";
import { sureWords } from "./words.ts";

export default function PdfReport({ report }: { report: PdfImported }) {
  const session = useEngineSession();
  const i18n = useI18n();
  const { t, tp } = i18n;
  const container = usePortalContainer();
  const [open, setOpen] = useState(true);
  const pick = usePick();

  const doubts = report.doubts.length;

  /** Selects what a doubt is about and goes to it; without objects, to its sheet. */
  const show = async (doubt: PdfDoubt) => {
    const sheet = report.sheets.find((s) => s.sheet === doubt.sheet);
    const quiet = () => undefined;
    if (doubt.handles.length > 0) {
      await session.runCommand("select", { handles: doubt.handles }).catch(quiet);
      await session.runCommand("zoom", { mode: "object", handles: doubt.handles }).catch(quiet);
    } else if (sheet !== undefined) {
      await session.runCommand("zoom", { mode: "window", p1: sheet.area[0], p2: sheet.area[1] }).catch(quiet);
    }
  };

  const panel = (
    <section
      aria-label={t("PDF import report")}
      // Out of the way while points are picked: the pick's own bar says what to do.
      className={cx(
        pick.picking ? "hidden" : "flex",
        "fixed end-3 top-24 z-(--bc-z-overlay) max-h-[calc(100dvh-12rem)] w-[min(21rem,calc(100vw-1.5rem))] flex-col",
        "rounded-lg border border-field-border bg-panel text-ui text-text shadow-2xl",
      )}
    >
      <div className="flex shrink-0 items-center gap-2 border-b border-panel-border py-1 ps-3 pe-1">
        <h2 className="m-0 min-w-0 flex-1 truncate text-ui font-semibold">
          {doubts === 0
            ? t("PDF imported")
            : tp("PDF imported: {n} thing to check|PDF imported: {n} things to check", doubts)}
        </h2>
        <IconButton
          icon={open ? "chevron-up" : "chevron-down"}
          label={open ? t("Fold the report away") : t("Show the report")}
          aria-expanded={open}
          onClick={() => setOpen(!open)}
        />
        <IconButton icon="close" label={t("Close the report")} onClick={() => dismissReport(session)} />
      </div>
      {open ? (
        <div className="flex min-h-0 flex-col gap-3 overflow-auto p-3">
          <ul className="m-0 flex list-none flex-col gap-2 p-0">
            {report.sheets.map((sheet) => (
              <Converted key={sheet.sheet} sheet={sheet} />
            ))}
          </ul>
          {doubts === 0 ? null : (
            <div>
              <h3 className="m-0 mb-1 text-ui font-semibold">{t("Please check these")}</h3>
              <ul className="m-0 list-none p-0">
                {report.doubts.map((doubt, i) => (
                  // biome-ignore lint/suspicious/noArrayIndexKey: a doubt has no identity of its own.
                  <li key={i}>
                    <button
                      type="button"
                      className="w-full cursor-default rounded-sm px-1 py-1 text-start hover:bg-control-hover focus-visible:outline-2 focus-visible:outline-focus-ring"
                      onClick={() => void show(doubt)}
                    >
                      {doubtWords(i18n, doubt)}
                    </button>
                  </li>
                ))}
              </ul>
            </div>
          )}
          <ScaleCorrection pick={pick} />
        </div>
      ) : null}
    </section>
  );
  return (
    <>
      {createPortal(panel, container ?? document.body)}
      {pick.bar}
    </>
  );
}

function Converted({ sheet }: { sheet: PdfConverted }) {
  const i18n = useI18n();
  const objects = Object.values(sheet.objects).reduce((sum, n) => sum + n, 0);
  return (
    <li className="rounded-bc border border-panel-border px-2 py-1">
      <p className="m-0 font-medium">{sheet.name}</p>
      <p className="m-0 text-xs text-text-dim">{i18n.tp("{n} object|{n} objects", objects)}</p>
      {sheet.views.map((view, i) => (
        // biome-ignore lint/suspicious/noArrayIndexKey: a view has no identity of its own.
        <p key={i} className="m-0 text-xs">
          <span className="text-text-dim">
            {view.title === undefined ? "" : `${view.title}: `}
            {view.scale === undefined ? "" : `${view.scale}. `}
          </span>
          <span className={view.sure === "doubtful" || view.sure === "unknown" ? "text-warn" : ""}>
            {sureWords(i18n, view)}
          </span>
        </p>
      ))}
    </li>
  );
}

/** What `pdf.scale` did: the sheet, its new size and what is on it; `plain` when it did not tell. */
type Scaled = { readonly name: string; readonly percent: number; readonly objects: number } | "plain";

function scaled(value: unknown): Scaled {
  const v = (value ?? {}) as { name?: unknown; factor?: unknown; objects?: unknown };
  return typeof v.name === "string" && typeof v.factor === "number" && typeof v.objects === "number"
    ? { name: v.name, percent: Math.round(v.factor * 10_000) / 100, objects: v.objects }
    : "plain";
}

/** Two points on the drawing and the length they really are: the engine makes the sheet that large. */
function ScaleCorrection({ pick }: { pick: ReturnType<typeof usePick> }) {
  const session = useEngineSession();
  const i18n = useI18n();
  const { t, tp } = i18n;
  const id = useId();
  const [points, setPoints] = useState<readonly [PickedPoint, PickedPoint] | null>(null);
  const [length, setLength] = useState("");
  const [said, setSaid] = useState<Scaled | null>(null);
  const [error, setError] = useState<unknown>(null);
  const [busy, setBusy] = useState(false);

  const choose = async () => {
    setSaid(null);
    setError(null);
    setPoints(null);
    const first = await pick.start({ mode: "point", message: t("Pick one end of a length you know") });
    const a = first?.points[0];
    if (a === undefined) return;
    const second = await pick.start({ mode: "point", message: t("Pick the other end") });
    const b = second?.points[0];
    if (b !== undefined) setPoints([a, b]);
  };

  const apply = async (event: FormEvent) => {
    event.preventDefault();
    if (points === null || length.trim() === "" || busy) return;
    setBusy(true);
    try {
      const value = await session.runCommand("pdf.scale", {
        points: [
          [points[0][0], points[0][1]],
          [points[1][0], points[1][1]],
        ],
        length: length.trim(),
      });
      setSaid(scaled(value));
      setError(null);
      setPoints(null);
      setLength("");
    } catch (e) {
      setError(e);
    } finally {
      setBusy(false);
    }
  };

  return (
    <div className="flex flex-col gap-2 border-t border-panel-border pt-3">
      <Button onClick={() => void choose()}>{t("Correct the scale with a known length")}</Button>
      {points === null ? null : (
        <form onSubmit={apply} className="flex flex-col gap-1">
          <label htmlFor={id}>{t("How long is it really?")}</label>
          <div className="flex gap-2">
            <Input
              id={id}
              autoFocus
              autoComplete="off"
              placeholder={"12'-6\", 3.5 m"}
              value={length}
              onChange={(event) => setLength(event.target.value)}
            />
            <Button type="submit" variant="primary" disabled={length.trim() === "" || busy}>
              {t("Apply")}
            </Button>
          </div>
        </form>
      )}
      {said === null ? null : (
        <p role="status" className="m-0">
          {said === "plain"
            ? t("The scale is corrected.")
            : tp(
                "{name} is now {percent}% of the size it was: {n} object|{name} is now {percent}% of the size it was: {n} objects",
                said.objects,
                { name: said.name, percent: new Intl.NumberFormat(i18n.locale).format(said.percent) },
              )}
        </p>
      )}
      {error === null ? null : (
        <p role="alert" className="m-0 text-danger">
          {errorWords(i18n, error)}
        </p>
      )}
    </div>
  );
}
