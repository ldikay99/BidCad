import type { HandleHint } from "@bidcad/protocol";
import { cx, Input } from "@bidcad/ui-kit";
import { useEffect, useLayoutEffect, useRef } from "react";
import { useCursorState, useEngineSession, useEngineState } from "../../engine/index.ts";
import { useI18n } from "../../i18n/index.ts";
import { view3dRequest } from "../three/actions.ts";
import { captureHandleKeys } from "../three/handleKeys.ts";
import { keepHandle } from "../three/handlePrefs.ts";
import { useDrawingUnits } from "../units/DrawingUnits.tsx";
import { handleMore, handleName, handleValue } from "./handleText.ts";
import { placeTip } from "./tip.ts";

const TIP =
  "absolute z-(--bc-z-overlay) flex items-center gap-1.5 whitespace-nowrap rounded-sm border border-field-border bg-chrome-alt px-1.5 py-0.5 text-xs text-text shadow";

/**
 * What the handle on the selection does, beside the pointer: the part under it, how far it was pulled or
 * turned, the number typed for it; and after a click on a part a field for that number.
 */
export function HandleTip() {
  const session = useEngineSession();
  const ready = useEngineState((s) => s.status === "ready");
  useEffect(() => captureHandleKeys(session), [session]);
  useEffect(() => (ready ? keepHandle(session) : undefined), [session, ready]);
  const hint = useCursorState((s) => s.cursor?.handle ?? null);
  // A finger in the 3D view turns the view as well: it is told only what it pulls.
  const at = useCursorState((s) => s.pointer ?? (s.cursor?.handle?.by === undefined ? null : s.finger));
  if (hint === null) return null;
  if (hint.asks !== undefined) return <HandleField key={hint.part} hint={hint} at={hint.asks} />;
  return at === null ? null : <Tip hint={hint} at={at} />;
}

/** The frame around the small picture of what a camera sees while it is moved; the picture is the engine's. */
export function CameraPicture() {
  const { t } = useI18n();
  const picture = useCursorState((s) => s.cursor?.picture ?? null);
  const half = useEngineState((s) => (s.view3d?.split?.shown === true ? s.view3d.split.model : null));
  if (picture === null) return null;
  const [x, y, width, height] = picture;
  return (
    <div
      data-testid="camera-picture"
      className="absolute z-(--bc-z-overlay) rounded-sm border border-field-border shadow"
      style={{
        left: x + (half?.x ?? 0) - 1,
        top: y + (half?.y ?? 0) - 1,
        width: width + 2,
        height: height + 2,
      }}
    >
      <span className="absolute bottom-1 start-1 rounded-sm bg-chrome-alt px-1.5 py-0.5 text-xs text-text">
        {t("What the camera sees")}
      </span>
    </div>
  );
}

function useValue(hint: HandleHint): string | null {
  const { locale } = useI18n();
  const metresPerUnit = useEngineState((s) => s.view3d?.metresPerUnit ?? 0);
  const units = useDrawingUnits();
  const style = { metresPerUnit, locale, ...units };
  if (hint.by === undefined) return null;
  // How long it is, and how much that is more or less.
  if (hint.size !== undefined)
    return `${handleValue(hint.part, [hint.size], style)} (${handleMore(hint.by[0] ?? 0, style)})`;
  return handleValue(hint.part, hint.by, style);
}

function Tip({ hint, at }: { hint: HandleHint; at: { x: number; y: number } }) {
  const { t } = useI18n();
  const tip = useRef<HTMLDivElement>(null);
  const value = useValue(hint);
  const finger = useCursorState((s) => s.finger !== null);
  // Its size is known when it is there, and changes with what it says.
  useLayoutEffect(() => {
    if (tip.current !== null) placeTip(tip.current, at, finger);
  });
  return (
    <div
      ref={tip}
      data-testid="handle-hint"
      data-part={hint.part}
      data-caught={hint.caught || undefined}
      className={TIP}
    >
      {value === null ? (
        <>
          {handleName(t, hint.part)}
          {/^(move|turn|size)/.test(hint.part) ? (
            <span className="text-text-faint">{t("Click: type a number")}</span>
          ) : null}
        </>
      ) : (
        <>
          {hint.copy ? <span className="text-accent">{t("Copy")}</span> : null}
          {hint.text === undefined ? null : (
            <span
              className={cx("border-b font-mono", hint.wrong ? "border-danger text-danger" : "border-accent")}
            >
              {hint.text}
            </span>
          )}
          <span className={cx("tabular-nums", hint.caught && "text-(--bc-snap)")}>{value}</span>
        </>
      )}
    </div>
  );
}

function HandleField({ hint, at }: { hint: HandleHint; at: [number, number] }) {
  const { t } = useI18n();
  const session = useEngineSession();
  const box = useRef<HTMLDivElement>(null);
  const field = useRef<HTMLInputElement>(null);
  const value = useValue(hint);
  const [x, y] = at;
  useLayoutEffect(() => {
    if (box.current !== null) placeTip(box.current, { x, y });
  });
  useEffect(() => field.current?.focus(), []);
  const send = (params: { text?: string; act?: "done" | "drop" }) =>
    void view3dRequest(session, "view3d.handle", params);
  const name = handleName(t, hint.part);
  return (
    <div ref={box} data-testid="handle-field" className={cx(TIP, "pointer-events-auto")}>
      <span>{name}</span>
      <Input
        ref={field}
        aria-label={name}
        aria-invalid={hint.wrong || undefined}
        className="h-6 w-24 font-mono text-xs pointer-coarse:h-9 pointer-coarse:text-base"
        inputMode="text"
        autoComplete="off"
        spellCheck={false}
        defaultValue=""
        placeholder={value ?? ""}
        onChange={(e) => send({ text: e.currentTarget.value })}
        onKeyDown={(e) => {
          if (e.nativeEvent.isComposing) return;
          if (e.key === "Enter") send({ act: "done" });
          else if (e.key === "Escape") send({ act: "drop" });
          else return;
          e.preventDefault();
          e.stopPropagation();
        }}
      />
    </div>
  );
}
