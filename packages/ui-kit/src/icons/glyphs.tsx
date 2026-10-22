import type { ReactNode, SVGProps } from "react";

/*
 * BidCad placeholder icon set. All glyphs are original, drawn on a 24x24 grid with a 1.5 px stroke in
 * currentColor, so they follow the text colour tokens. The full set is drawn by the design owner later.
 */

export interface IconProps extends Omit<SVGProps<SVGSVGElement>, "children" | "viewBox" | "title"> {
  /** Rendered size in CSS pixels (square). */
  size?: number;
  /** Accessible name. Without it the icon is decorative and hidden from assistive technology. */
  title?: string;
}

function Svg({ size = 24, title, children, ...rest }: IconProps & { children: ReactNode }) {
  return (
    // biome-ignore lint/a11y/noSvgWithoutTitle: the <title> is rendered when a title prop is given; otherwise the icon is decorative and aria-hidden.
    <svg
      xmlns="http://www.w3.org/2000/svg"
      width={size}
      height={size}
      viewBox="0 0 24 24"
      fill="none"
      stroke="currentColor"
      strokeWidth={1.5}
      strokeLinecap="round"
      strokeLinejoin="round"
      role={title === undefined ? "presentation" : "img"}
      aria-hidden={title === undefined ? true : undefined}
      focusable="false"
      {...rest}
    >
      {title === undefined ? null : <title>{title}</title>}
      {children}
    </svg>
  );
}

export function LineIcon(props: IconProps) {
  return (
    <Svg {...props}>
      <path d="M6 18 18 6" />
      <rect x="3.5" y="16.5" width="3" height="3" />
      <rect x="17.5" y="4.5" width="3" height="3" />
    </Svg>
  );
}

export function CircleIcon(props: IconProps) {
  return (
    <Svg {...props}>
      <circle cx="12" cy="12" r="8" />
      <path d="M12 10.5v3M10.5 12h3" />
    </Svg>
  );
}

export function ArcIcon(props: IconProps) {
  return (
    <Svg {...props}>
      <path d="M4.5 17a9 9 0 0 1 15 0" />
      <circle cx="4.5" cy="17" r="1.25" />
      <circle cx="19.5" cy="17" r="1.25" />
    </Svg>
  );
}

export function RectangleIcon(props: IconProps) {
  return (
    <Svg {...props}>
      <rect x="4" y="7" width="16" height="10" rx="0.5" />
    </Svg>
  );
}

export function PolylineIcon(props: IconProps) {
  return (
    <Svg {...props}>
      <path d="M4 17 9 8l5 8 6-10" />
      <circle cx="4" cy="17" r="1.25" />
      <circle cx="9" cy="8" r="1.25" />
      <circle cx="14" cy="16" r="1.25" />
      <circle cx="20" cy="6" r="1.25" />
    </Svg>
  );
}

export function MoveIcon(props: IconProps) {
  return (
    <Svg {...props}>
      <path d="M12 3v18M3 12h18" />
      <path d="m9.5 5.5 2.5-2.5 2.5 2.5M9.5 18.5l2.5 2.5 2.5-2.5M5.5 9.5 3 12l2.5 2.5M18.5 9.5 21 12l-2.5 2.5" />
    </Svg>
  );
}

export function CopyIcon(props: IconProps) {
  return (
    <Svg {...props}>
      <rect x="8" y="8" width="12" height="12" rx="1" />
      <path d="M16 8V5a1 1 0 0 0-1-1H5a1 1 0 0 0-1 1v10a1 1 0 0 0 1 1h3" />
    </Svg>
  );
}

export function RotateIcon(props: IconProps) {
  return (
    <Svg {...props}>
      <path d="M19 12a7 7 0 1 1-2.05-4.95" />
      <path d="M19 4v4h-4" />
    </Svg>
  );
}

export function TrimIcon(props: IconProps) {
  return (
    <Svg {...props}>
      <path d="M12 3v18" />
      <path d="M3 12h9" />
      <path d="M15 12h1.5M19 12h2" strokeDasharray="0.1 3" />
    </Svg>
  );
}

export function EraseIcon(props: IconProps) {
  return (
    <Svg {...props}>
      <path d="M4.5 14.5 12 7l6 6-7.5 7.5z" />
      <path d="M8.25 10.75 14.25 16.75" />
      <path d="M13 20.5h7.5" />
    </Svg>
  );
}

export function LayersIcon(props: IconProps) {
  return (
    <Svg {...props}>
      <path d="M12 4 3.5 8.5 12 13l8.5-4.5z" />
      <path d="m3.5 12.5 8.5 4.5 8.5-4.5" />
      <path d="m3.5 16.5 8.5 4.5 8.5-4.5" />
    </Svg>
  );
}

export function PropertiesIcon(props: IconProps) {
  return (
    <Svg {...props}>
      <path d="M4 7h3M11 7h9M4 12h9M17 12h3M4 17h6M14 17h6" />
      <circle cx="9" cy="7" r="2" />
      <circle cx="15" cy="12" r="2" />
      <circle cx="12" cy="17" r="2" />
    </Svg>
  );
}

export function UndoIcon(props: IconProps) {
  return (
    <Svg {...props}>
      <path d="M9 7.5 4.5 12 9 16.5" />
      <path d="M5 12h9a4.5 4.5 0 0 1 0 9h-4" />
    </Svg>
  );
}

export function RedoIcon(props: IconProps) {
  return (
    <Svg {...props}>
      <path d="m15 7.5 4.5 4.5-4.5 4.5" />
      <path d="M19 12h-9a4.5 4.5 0 0 0 0 9h4" />
    </Svg>
  );
}

export function SaveIcon(props: IconProps) {
  return (
    <Svg {...props}>
      <path d="M5 4h11l3 3v12a1 1 0 0 1-1 1H6a1 1 0 0 1-1-1z" />
      <path d="M8 4v5h7V4M8 20v-6h8v6" />
    </Svg>
  );
}

export function OpenIcon(props: IconProps) {
  return (
    <Svg {...props}>
      <path d="M3.5 18.5V6.5a1 1 0 0 1 1-1h4.2l2 2.5h7.8a1 1 0 0 1 1 1V11" />
      <path d="m3.5 18.5 2.6-7.5H21l-2.6 7.5z" />
    </Svg>
  );
}

export function NewIcon(props: IconProps) {
  return (
    <Svg {...props}>
      <path d="M6 3.5h8l4 4v13H6z" />
      <path d="M14 3.5v4h4M12 11v6M9 14h6" />
    </Svg>
  );
}

export function ZoomExtentsIcon(props: IconProps) {
  return (
    <Svg {...props}>
      <path d="M4 9V4h5M15 4h5v5M20 15v5h-5M9 20H4v-5" />
      <rect x="8" y="8" width="8" height="8" />
    </Svg>
  );
}

export function SunIcon(props: IconProps) {
  return (
    <Svg {...props}>
      <circle cx="12" cy="12" r="4" />
      <path d="M12 3v2M12 19v2M3 12h2M19 12h2M5.6 5.6 7 7M17 17l1.4 1.4M5.6 18.4 7 17M17 7l1.4-1.4" />
    </Svg>
  );
}

export function MoonIcon(props: IconProps) {
  return (
    <Svg {...props}>
      <path d="M20 14.5A8 8 0 0 1 9.5 4 8 8 0 1 0 20 14.5z" />
    </Svg>
  );
}

export function CloseIcon(props: IconProps) {
  return (
    <Svg {...props}>
      <path d="m6 6 12 12M18 6 6 18" />
    </Svg>
  );
}

export function PlusIcon(props: IconProps) {
  return (
    <Svg {...props}>
      <path d="M12 5v14M5 12h14" />
    </Svg>
  );
}
