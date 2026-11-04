import type { ReactNode } from "react";
import { cx } from "../cx.ts";
import { Tooltip } from "./Tooltip.tsx";

export interface FieldGroupProps {
  /** The group's title (already translated); it names the group for assistive technology. */
  legend: string;
  children: ReactNode;
  className?: string;
}

/** A titled group of related controls (a framed `fieldset`), as desktop dialogs draw them. */
export function FieldGroup({ legend, children, className }: FieldGroupProps) {
  return (
    <fieldset className={cx("m-0 min-w-0 rounded-bc border border-panel-border px-3 pt-1 pb-2", className)}>
      <legend className="px-1 text-xs font-semibold text-text-dim">{legend}</legend>
      <div className="flex flex-col gap-1">{children}</div>
    </fieldset>
  );
}

export interface FieldProps {
  /** The label (already translated). */
  label: string;
  /** The id of the control the label names. */
  htmlFor?: string;
  /** The engine's refusal, shown under the control. */
  error?: string | null | undefined;
  children: ReactNode;
  className?: string;
}

/** A label and its control on one line. */
export function Field({ label, htmlFor, error, children, className }: FieldProps) {
  return (
    <div className={cx("grid grid-cols-[minmax(96px,40%)_1fr] items-center gap-x-2 gap-y-px", className)}>
      <Tooltip content={label} onlyWhenTruncated>
        <label htmlFor={htmlFor} className="truncate text-ui text-text-dim">
          {label}
        </label>
      </Tooltip>
      <div className="min-w-0">{children}</div>
      {error === null || error === undefined || error === "" ? null : (
        <p role="alert" className="col-start-2 text-xs text-danger">
          {error}
        </p>
      )}
    </div>
  );
}
