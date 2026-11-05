import { type Ref, useEffect } from "react";
import { lockPageScroll } from "./scrollLock.ts";

export interface ModalOverlayProps {
  /** Mirrors the surface's open state: `data-state` drives the fade-out that the exit animation waits for. */
  open: boolean;
  className: string;
  ref?: Ref<HTMLDivElement>;
}

/**
 * The dimmed backdrop of a modal surface, in place of Radix's `Dialog.Overlay`: that one wraps itself in
 * `react-remove-scroll`, whose scroll lock injects an inline `<style>` element a strict Content-Security-Policy
 * blocks. This one locks the page's scroll through the CSSOM (`lockPageScroll`) while it is mounted. Render
 * it as a direct child of the Radix `Portal`, which mounts it with the surface, keeps it through the exit
 * animation and hands it a `ref`. Its class must give it `pointer-events: auto`: Radix switches pointer events
 * off on the page behind a modal, and a press on the backdrop is what dismisses the surface.
 */
export function ModalOverlay({ open, className, ref }: ModalOverlayProps) {
  useEffect(() => lockPageScroll(), []);
  return <div ref={ref} className={className} data-modal-backdrop="" data-state={open ? "open" : "closed"} />;
}
