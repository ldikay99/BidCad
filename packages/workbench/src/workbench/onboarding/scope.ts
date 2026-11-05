/**
 * Where a step looks for its control: the workbench and, beside it, the overlay container that holds the
 * drawers, sheets and popovers (a drawer's controls are not inside the workbench's own element).
 */
export interface Scope {
  queryAll(selector: string): HTMLElement[];
}

/** A scope over several containers, searched in order. */
export function scopeOf(...containers: readonly ParentNode[]): Scope {
  return {
    queryAll: (selector) => containers.flatMap((c) => [...c.querySelectorAll<HTMLElement>(selector)]),
  };
}
