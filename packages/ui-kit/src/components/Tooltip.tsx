import { Tooltip as TooltipPrimitive } from "radix-ui";
import type { ReactNode } from "react";
import { usePortalContainer } from "../portal.tsx";

export interface TooltipProps {
  /** Tooltip text (already translated). */
  content: ReactNode;
  /** The element that triggers the tooltip; it must accept a ref and DOM props. */
  children: ReactNode;
  side?: "top" | "right" | "bottom" | "left";
}

export function Tooltip({ content, children, side = "bottom" }: TooltipProps) {
  const container = usePortalContainer();
  return (
    <TooltipPrimitive.Provider delayDuration={500} skipDelayDuration={200}>
      <TooltipPrimitive.Root>
        <TooltipPrimitive.Trigger asChild>{children}</TooltipPrimitive.Trigger>
        <TooltipPrimitive.Portal container={container}>
          <TooltipPrimitive.Content
            side={side}
            sideOffset={6}
            className="z-(--bc-z-tooltip) max-w-72 rounded-bc border border-field-border bg-chrome-alt px-3 py-1 text-ui text-text shadow-lg"
          >
            {content}
          </TooltipPrimitive.Content>
        </TooltipPrimitive.Portal>
      </TooltipPrimitive.Root>
    </TooltipPrimitive.Provider>
  );
}
