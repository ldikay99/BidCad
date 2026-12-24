// Import PDF: all sheets of the file in a strip, the one in front large above it, and a check mark on those
// that become plans. Nothing is converted until "Convert" is pressed, and only the marked sheets are.
import { Button, cx, Input, Sheet, useBreakpoint } from "@bidcad/ui-kit";
import { type FormEvent, useEffect, useRef, useState } from "react";
import { useEngineSession, useFileActions } from "../../engine/index.ts";
import { useI18n } from "../../i18n/index.ts";
import {
  bringToFront,
  type Choice,
  filterSheets,
  markAll,
  markDrawings,
  markNone,
  sheetNumber,
  startChoice,
  toggle,
} from "./choice.ts";
import { errorCode, type PdfImportOptions, type PdfProgress, type PdfSheet } from "./contract.ts";
import { convertSheets } from "./convert.ts";
import { DEFAULT_SETTINGS, ImportOptions, type Settings, scaleLooksRight } from "./ImportOptions.tsx";
import { LargeView } from "./LargeView.tsx";
import { choosePdfFile, closePdfImport, openPdfImport, type PdfState, showReport } from "./open.ts";
import { SheetStrip } from "./SheetStrip.tsx";
import { errorWords } from "./said.ts";
import { type Sheets, useSheets } from "./useSheets.ts";
import { progressShare, stageWords } from "./words.ts";

/** From how many sheets on a filter is worth its place. */
const FILTER_FROM = 13;

interface Running {
  readonly controller: AbortController;
  readonly progress: PdfProgress;
}

export default function PdfWindow({ job }: { job: NonNullable<PdfState["job"]> }) {
  const session = useEngineSession();
  const files = useFileActions();
  const i18n = useI18n();
  const { t, tp } = i18n;
  const breakpoint = useBreakpoint();
  const compact = breakpoint.width === "xs" || breakpoint.width === "s" || breakpoint.short;
  const sheets = useSheets(job.file);
  const { state } = sheets;
  const opened = state.phase === "open" ? state : null;

  const [picked, setChoice] = useState<Choice | null>(null);
  const [settings, setSettings] = useState<Settings>(DEFAULT_SETTINGS);
  const [filter, setFilter] = useState("");
  const [large, setLarge] = useState(false);
  const [showOptions, setShowOptions] = useState(false);
  const [running, setRunning] = useState<Running | null>(null);
  const [error, setError] = useState<unknown>(null);

  // A conversion does not go on behind a window that is gone.
  const working = useRef<AbortController | null>(null);
  useEffect(() => () => working.current?.abort(), []);

  const choice = picked ?? startChoice(opened?.count ?? 0);
  const count = opened?.count ?? 0;
  const known: ReadonlyMap<number, PdfSheet> = opened?.sheets ?? new Map();
  const shown = filterSheets(count, known, filter);
  const marked = choice.marked.size;
  const reading = opened !== null && opened.failed === null && opened.sheets.size < count;
  const scaleWrong = settings.scaleMode === "typed" && !scaleLooksRight(settings.scale);
  const front = known.get(choice.front);

  const close = () => closePdfImport(session);
  const stop = () => {
    running?.controller.abort();
    setRunning(null);
  };

  // Esc stops what runs, else leaves the large view, else clears the filter, else closes.
  const handleOpenChange = (open: boolean) => {
    if (open) return;
    if (running !== null) {
      if (running.progress.stage !== "placing") stop();
    } else if (large) setLarge(false);
    else if (filter !== "") setFilter("");
    else close();
  };

  const convert = async () => {
    if (opened === null || marked === 0 || scaleWrong || running !== null) return;
    const controller = new AbortController();
    working.current = controller;
    const chosen = [...choice.marked].sort((a, b) => a - b);
    const options: PdfImportOptions = {
      sheets: chosen,
      layers: "auto",
      leaveOut: settings.leaveOut ? ["titleBlock", "notes", "tables", "legends"] : [],
      separate: true,
      ...(settings.scaleMode === "typed" ? { scale: settings.scale.trim() } : {}),
    };
    setError(null);
    setRunning({
      controller,
      progress: { stage: "converting", sheet: chosen[0] ?? 0, done: 0, of: chosen.length, fraction: 0 },
    });
    try {
      const result = await convertSheets(session, files, {
        reader: opened.reader,
        options,
        name: job.file.name,
        signal: controller.signal,
        onProgress: (progress) =>
          setRunning((now) => (now?.controller === controller ? { controller, progress } : now)),
      });
      showReport(session, result);
      close();
    } catch (e) {
      if (!controller.signal.aborted && errorCode(e) !== "stopped") setError(e);
      setRunning((now) => (now?.controller === controller ? null : now));
    }
  };

  const nameOf = (place: number) => {
    const sheet = known.get(place);
    return sheet === undefined ? t("page {page}", { page: place }) : sheetNumber(sheet);
  };

  return (
    <Sheet
      open
      onOpenChange={handleOpenChange}
      title={t("Import PDF: {name}", { name: job.file.name })}
      description={t("Look at the sheets and mark the ones to turn into plans.")}
      closeButton={false}
      bodyClassName="p-0"
      footer={
        <div className="flex flex-wrap items-center justify-end gap-x-3 gap-y-2 border-t border-panel-border px-4 py-3">
          <div className="me-auto min-w-0 flex-1 basis-48 text-ui">
            {running !== null ? (
              <Progress
                text={stageWords(t, running.progress, nameOf(running.progress.sheet))}
                share={progressShare(running.progress)}
              />
            ) : error !== null ? (
              <p role="alert" className="m-0 text-danger">
                {errorWords(i18n, error)}
              </p>
            ) : opened !== null && opened.failed !== null ? (
              <p role="alert" className="m-0 text-danger">
                {errorWords(i18n, opened.failed)}
              </p>
            ) : reading ? (
              <Progress
                text={t("Reading sheet {n} of {count}", { n: opened.sheets.size + 1, count })}
                share={opened.sheets.size / count}
              />
            ) : (
              <p role="status" className="m-0 text-text-dim">
                {opened === null ? null : tp("{n} sheet in this file|{n} sheets in this file", count)}
              </p>
            )}
          </div>
          {running === null ? (
            <Button onClick={close}>{t("Cancel")}</Button>
          ) : (
            <Button disabled={running.progress.stage === "placing"} onClick={stop}>
              {t("Stop")}
            </Button>
          )}
          {opened === null ? null : (
            <Button
              variant="primary"
              disabled={marked === 0 || scaleWrong || running !== null}
              onClick={() => void convert()}
            >
              {marked === 0 ? t("Convert sheets") : tp("Convert {n} sheet|Convert {n} sheets", marked)}
            </Button>
          )}
        </div>
      }
    >
      {/* biome-ignore lint/a11y/noStaticElementInteractions: a file dropped here must not replace the page. */}
      <div
        className="flex h-full min-h-0 flex-col"
        onDragOver={(event) => event.preventDefault()}
        onDrop={(event) => event.preventDefault()}
      >
        {opened === null ? (
          <Waiting sheets={sheets} name={job.file.name} />
        ) : (
          <div
            inert={running !== null}
            className={cx("flex min-h-0 flex-1", compact ? "flex-col" : "flex-row")}
          >
            <div className="flex min-h-0 min-w-0 flex-1 flex-col">
              <LargeView
                reader={opened.reader}
                pictures={opened.pictures}
                place={choice.front}
                sheet={front}
                marked={choice.marked.has(choice.front)}
                onToggle={() => setChoice(toggle(choice, choice.front))}
                onStep={(step) => {
                  const next = shown[shown.indexOf(choice.front) + step];
                  if (next !== undefined) setChoice(bringToFront(choice, next));
                }}
                large={large}
                onLarge={setLarge}
              />
              {large ? null : (
                <>
                  {compact && showOptions ? (
                    <div className="max-h-[36vh] shrink-0 overflow-auto border-t border-panel-border">
                      <ImportOptions settings={settings} onSettings={setSettings} sheet={front} />
                    </div>
                  ) : null}
                  <div className="flex shrink-0 flex-wrap items-center gap-2 border-t border-panel-border px-3 py-2">
                    <Button onClick={() => setChoice(markAll(choice, shown))}>{t("Mark all")}</Button>
                    <Button onClick={() => setChoice(markNone(choice, shown))}>{t("Unmark all")}</Button>
                    <Button
                      disabled={reading}
                      onClick={() => setChoice(markDrawings(choice, shown, opened.sheets))}
                    >
                      {t("Only the drawings")}
                    </Button>
                    {compact ? (
                      <Button aria-expanded={showOptions} onClick={() => setShowOptions(!showOptions)}>
                        {t("Options")}
                      </Button>
                    ) : null}
                    {count >= FILTER_FROM ? (
                      <div className="w-56 max-w-full">
                        <Input
                          type="search"
                          aria-label={t("Filter by number or title")}
                          placeholder={t("Filter by number or title")}
                          value={filter}
                          onChange={(event) => setFilter(event.target.value)}
                          onKeyDown={(event) => {
                            if (event.key === "Enter") event.preventDefault();
                          }}
                        />
                      </div>
                    ) : null}
                    <p aria-live="polite" className="m-0 ms-auto text-ui text-text-dim tabular-nums">
                      {t("{marked} of {count} marked", { marked, count })}
                    </p>
                  </div>
                  {shown.length === 0 ? (
                    <p className="m-0 flex h-24 shrink-0 items-center justify-center text-ui text-text-dim">
                      {t("No sheet matches the filter.")}
                    </p>
                  ) : (
                    <SheetStrip
                      pictures={opened.pictures}
                      sheets={opened.sheets}
                      shown={shown}
                      choice={choice}
                      onChoice={setChoice}
                      onLarge={(sheet) => {
                        setChoice(bringToFront(choice, sheet));
                        setLarge(true);
                      }}
                      size={breakpoint.short ? "short" : compact ? "narrow" : "wide"}
                    />
                  )}
                </>
              )}
            </div>
            {compact || large ? null : (
              <aside
                aria-label={t("Conversion options")}
                className="w-72 shrink-0 overflow-auto border-s border-panel-border"
              >
                <ImportOptions settings={settings} onSettings={setSettings} sheet={front} />
              </aside>
            )}
          </div>
        )}
      </div>
    </Sheet>
  );
}

function Progress({ text, share }: { text: string; share: number }) {
  const percent = Math.round(share * 100);
  return (
    <div className="flex flex-col gap-1">
      <p role="status" className="m-0 truncate text-text-dim">
        {text}
      </p>
      <div
        role="progressbar"
        aria-label={text}
        aria-valuemin={0}
        aria-valuemax={100}
        aria-valuenow={percent}
        className="h-1.5 w-full max-w-72 overflow-hidden rounded-full bg-field"
      >
        <div className="h-full bg-accent" style={{ width: `${percent}%` }} />
      </div>
    </div>
  );
}

/** Before the sheets: opening, the password, or why the file cannot be read. */
function Waiting({ sheets, name }: { sheets: Sheets; name: string }) {
  const i18n = useI18n();
  const { t } = i18n;
  const session = useEngineSession();
  const [password, setPassword] = useState("");
  const { state } = sheets;

  const unlock = (event: FormEvent) => {
    event.preventDefault();
    if (password !== "") sheets.unlock(password);
  };

  const other = () => {
    choosePdfFile((file) => {
      closePdfImport(session);
      openPdfImport(session, file);
    });
  };

  return (
    <div className="flex flex-1 flex-col items-center justify-center gap-3 p-6 text-center text-ui">
      {state.phase === "opening" ? (
        <p role="status" className="m-0 text-text-dim">
          {t("Opening {name}…", { name })}
        </p>
      ) : state.phase === "password" ? (
        <form onSubmit={unlock} className="flex w-full max-w-xs flex-col gap-3">
          <p className="m-0">{t("This file is protected. Type its password.")}</p>
          <Input
            type="password"
            autoFocus
            aria-label={t("Password")}
            aria-invalid={state.wrong}
            value={password}
            onChange={(event) => setPassword(event.target.value)}
          />
          {state.wrong ? (
            <p role="alert" className="m-0 text-danger">
              {t("That password does not open it.")}
            </p>
          ) : null}
          <Button type="submit" variant="primary" disabled={password === ""}>
            {t("Open")}
          </Button>
        </form>
      ) : state.phase === "error" ? (
        <>
          <p role="alert" className="m-0 max-w-prose">
            {errorWords(i18n, state.error)}
          </p>
          <Button onClick={other}>{t("Choose another file")}</Button>
        </>
      ) : null}
    </div>
  );
}
