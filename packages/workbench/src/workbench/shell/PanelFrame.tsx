import { type ReactNode, useId } from "react";

export interface PanelFrameProps {
  /** Panel title (already translated). */
  title: string;
  children: ReactNode;
  className?: string;
}

/** A titled dock panel: a labelled region with a header strip. */
export function PanelFrame({ title, children, className }: PanelFrameProps) {
  const headingId = useId();
  return (
    <section aria-labelledby={headingId} className={`flex min-h-0 flex-col bg-panel ${className ?? ""}`}>
      <h2
        id={headingId}
        className="border-b border-panel-border bg-chrome-alt px-3 py-1 text-xs font-semibold tracking-wide text-text-dim uppercase"
      >
        {title}
      </h2>
      <div className="min-h-0 flex-1 overflow-auto p-3">{children}</div>
    </section>
  );
}
