import { type PointerEvent, useEffect, useRef, useState } from "react";
import { useEngineSession } from "../../engine/index.ts";
import { useI18n } from "../../i18n/index.ts";
import { steerer } from "./walkView.ts";

/** How far the knob goes, CSS pixels, and the part of it that does nothing. */
const REACH = 38;
const REST = 0.12;

/** The first pointer of this device is a finger. */
export const touches = () => typeof matchMedia === "function" && matchMedia("(pointer: coarse)").matches;

function Stick({ which, label }: { which: "walk" | "look"; label: string }) {
  const session = useEngineSession();
  const knob = useRef<HTMLSpanElement>(null);
  const [steer] = useState(() => steerer(session, which));
  const held = useRef<{ id: number; x: number; y: number } | null>(null);
  const set = (x: number, y: number) => {
    if (knob.current !== null) knob.current.style.transform = `translate(${x * REACH}px, ${y * REACH}px)`;
    const far = Math.hypot(x, y);
    const k = far <= REST ? 0 : (far - REST) / (1 - REST) / far;
    // Forward and right, or the head right and up.
    if (which === "walk") steer(-y * k || 0, x * k || 0);
    else steer(x * k || 0, -y * k || 0);
  };
  const release = () => {
    if (held.current === null) return;
    held.current = null;
    set(0, 0);
  };
  // biome-ignore lint/correctness/useExhaustiveDependencies: a stick that goes away is let go of, once.
  useEffect(() => release, []);
  const move = (e: PointerEvent) => {
    const h = held.current;
    if (h === null || h.id !== e.pointerId) return;
    const [x, y] = [(e.clientX - h.x) / REACH, (e.clientY - h.y) / REACH];
    const k = 1 / Math.max(1, Math.hypot(x, y));
    set(x * k, y * k);
  };
  return (
    <div
      role="img"
      aria-label={label}
      data-stick={which}
      className="pointer-events-auto flex size-24 touch-none items-center justify-center rounded-full border border-panel-border bg-chrome-alt/70 select-none"
      onPointerDown={(e) => {
        e.currentTarget.setPointerCapture(e.pointerId);
        const box = e.currentTarget.getBoundingClientRect();
        held.current = { id: e.pointerId, x: box.left + box.width / 2, y: box.top + box.height / 2 };
        move(e);
      }}
      onPointerMove={move}
      onPointerUp={release}
      onPointerCancel={release}
      onLostPointerCapture={release}
      onContextMenu={(e) => e.preventDefault()}
    >
      <span ref={knob} className="size-10 rounded-full border border-field-border bg-control shadow" />
    </div>
  );
}

/** On a touch screen: one stick to walk and one to look around, in the lower corners. */
export function WalkSticks() {
  const { t } = useI18n();
  if (!touches()) return null;
  return (
    <div className="pointer-events-none flex w-full justify-between px-1">
      <Stick which="walk" label={t("Stick to walk")} />
      <Stick which="look" label={t("Stick to look around")} />
    </div>
  );
}
