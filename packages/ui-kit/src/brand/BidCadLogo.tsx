import type { SVGProps } from "react";
import { cx } from "../cx.ts";

/*
 * The BidCad mark: a rounded tile with a drafted "B" knocked out of it (a stem and two half-round bowls on
 * a 3-unit stroke), and one small square cut from the corner like a snap marker. The tile is a single
 * evenodd path in currentColor, so the mark follows the surrounding text colour in any theme and stays
 * legible at 16 px. The static favicon files in apps/web/public/brand are drawn from the same geometry.
 */
const TILE =
  "M8.5 2h15A6.5 6.5 0 0 1 30 8.5v15a6.5 6.5 0 0 1-6.5 6.5h-15A6.5 6.5 0 0 1 2 23.5v-15A6.5 6.5 0 0 1 8.5 2z";
const LETTER = "M9 7h8a4.5 4.5 0 0 1 0 9h1a4.5 4.5 0 0 1 0 9H9z";
const COUNTER_UPPER = "M12.5 10H17a2 2 0 0 1 0 4h-4.5z";
const COUNTER_LOWER = "M12.5 18H18a2 2 0 0 1 0 4h-5.5z";
const MARKER = "M23.5 5.5h3v3h-3z";

export const BIDCAD_MARK_PATH = `${TILE}${LETTER}${COUNTER_UPPER}${COUNTER_LOWER}${MARKER}`;

export interface BidCadLogoProps {
  /** `mark` is the tile alone; `full` adds the wordmark. */
  variant?: "mark" | "full";
  /** Height of the mark in CSS pixels. The wordmark scales with the surrounding font size. */
  size?: number;
  className?: string;
}

function BidCadMark({ size, ...rest }: { size: number } & Omit<SVGProps<SVGSVGElement>, "children">) {
  return (
    <svg
      xmlns="http://www.w3.org/2000/svg"
      width={size}
      height={size}
      viewBox="0 0 32 32"
      fill="currentColor"
      aria-hidden="true"
      focusable="false"
      {...rest}
    >
      <path fillRule="evenodd" d={BIDCAD_MARK_PATH} />
    </svg>
  );
}

/**
 * The BidCad logo. The brand name is never translated. The mark and "Bid" use currentColor; "Cad" uses the
 * accent token (falling back to currentColor outside the app), so the logo works on light and dark chrome.
 */
export function BidCadLogo({ variant = "full", size = 20, className }: BidCadLogoProps) {
  if (variant === "mark") {
    return (
      <span role="img" aria-label="BidCad" className={cx("inline-flex select-none", className)}>
        <BidCadMark size={size} />
      </span>
    );
  }
  return (
    <span className={cx("inline-flex items-center gap-2 select-none", className)}>
      <BidCadMark size={size} />
      <span className="text-title font-semibold tracking-tight">
        Bid<span style={{ color: "var(--bc-accent, currentColor)" }}>Cad</span>
      </span>
    </span>
  );
}
