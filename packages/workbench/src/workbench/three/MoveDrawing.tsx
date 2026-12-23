/** What the small moving pictures of the hints show. */
export type Gesture = "turn" | "slide" | "zoom" | "step" | "look" | "keys";

/** A house, or a room, that does what the hand beside it does (styles: `bc-hint-*`; still without motion). */
export function MoveDrawing({ gesture, finger }: { gesture: Gesture; finger: boolean }) {
  const line = {
    fill: "none",
    stroke: "currentColor",
    strokeWidth: 1.5,
    strokeLinecap: "round",
    strokeLinejoin: "round",
  } as const;
  const hand = finger ? (
    <circle r="4.5" className="fill-accent" />
  ) : (
    <path d="M0 0l0 11 2.8-2.6 1.9 4.2 2-1-1.9-4 3.8-.2z" className="fill-accent stroke-chrome-alt" />
  );
  return (
    <svg aria-hidden="true" viewBox="0 0 64 40" className="h-6 w-10 shrink-0 text-text sm:h-10 sm:w-16">
      {gesture === "turn" ? (
        <g className="bc-hint-turn">
          <path {...line} d="M20 16l12-6 12 6v12l-12 6-12-6zM20 16l12 6 12-6M32 22v12" />
        </g>
      ) : null}
      {gesture === "slide" ? (
        <g className="bc-hint-slide">
          <path {...line} d="M22 18l10-8 10 8v14H22zM29 32v-8h6v8" />
        </g>
      ) : null}
      {gesture === "zoom" ? (
        <g className="bc-hint-zoom">
          <path {...line} d="M22 18l10-8 10 8v14H22zM29 32v-8h6v8" />
        </g>
      ) : null}
      {gesture === "step" ? (
        <>
          <path {...line} d="M4 36L22 14h20l18 22M22 14V3M42 14V3" strokeOpacity={0.5} />
          <ellipse
            cx="34"
            cy="26"
            rx="8"
            ry="3.4"
            className="bc-hint-ring fill-none stroke-accent"
            strokeWidth={1.5}
          />
        </>
      ) : null}
      {gesture === "look" ? (
        <g className="bc-hint-slide">
          <path {...line} d="M8 32h48M14 32V12h12v20M36 14h12v9H36z" />
        </g>
      ) : null}
      {gesture === "keys" ? (
        <g {...line} className="text-text">
          <rect x="26" y="5" width="12" height="12" rx="2" className="bc-hint-key" />
          <path d="M12 21h10a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H14a2 2 0 0 1-2-2zM26 23a2 2 0 0 1 2-2h8a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2h-8a2 2 0 0 1-2-2zM40 21h10a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2h-8a2 2 0 0 1-2-2z" />
          <path
            d="M32 8.5v5M30 10.5l2-2 2 2M32 29.5v-5M30 27.5l2 2 2-2M20.5 27h-5M17.5 25l-2 2 2 2M43.5 27h5M46.5 25l2 2-2 2"
            strokeWidth={1.2}
          />
        </g>
      ) : (
        <g
          className={
            gesture === "step" ? "bc-hint-tap" : gesture === "zoom" ? "bc-hint-wheel" : "bc-hint-hand"
          }
        >
          <g transform={gesture === "step" ? "translate(34 26)" : "translate(32 26)"}>{hand}</g>
        </g>
      )}
    </svg>
  );
}
