import { Input } from "@bidcad/ui-kit";
import { type KeyboardEvent, useEffect, useRef, useState } from "react";
import { useI18n } from "../../../i18n/index.ts";
import type { TimelineControl } from "./control.ts";
import { clock, readClock } from "./scale.ts";

/** The present moment, shown and typed: "5" goes to second five, "0:05:12" to image twelve after it. */
export function TimeField({ control, fps }: { control: TimelineControl; fps: number }) {
  const { t } = useI18n();
  const input = useRef<HTMLInputElement>(null);
  const typing = useRef(false);
  const [wrong, setWrong] = useState(false);
  // It runs at every frame while the animation plays: written by hand, without rendering.
  useEffect(() => {
    const write = (time: number) => {
      if (input.current && !typing.current) input.current.value = clock(time, fps);
    };
    write(control.store.getState().time);
    return control.store.subscribe((s, was) => {
      if (s.time !== was.time) write(s.time);
    });
  }, [control, fps]);
  const end = () => {
    typing.current = false;
    setWrong(false);
    if (input.current) input.current.value = clock(control.store.getState().time, fps);
  };
  const handleKey = (e: KeyboardEvent<HTMLInputElement>) => {
    if (e.key !== "Enter" && e.key !== "Escape") return;
    e.preventDefault();
    e.stopPropagation();
    if (e.key === "Enter" && typing.current) {
      const time = readClock(e.currentTarget.value, fps);
      if (time === null) return;
      void control.seek(time);
    }
    end();
    // Space plays from here on.
    e.currentTarget.closest<HTMLElement>("[data-timeline]")?.focus({ preventScroll: true });
  };
  return (
    <Input
      ref={input}
      aria-label={t("Moment: minutes, seconds and images")}
      aria-invalid={wrong ? true : undefined}
      inputMode="decimal"
      defaultValue="0:00:00"
      onFocus={(e) => e.currentTarget.select()}
      onChange={(e) => {
        typing.current = true;
        setWrong(readClock(e.target.value, fps) === null);
      }}
      onKeyDown={handleKey}
      onBlur={end}
      className="w-17! shrink-0 px-1! text-center tabular-nums"
    />
  );
}
