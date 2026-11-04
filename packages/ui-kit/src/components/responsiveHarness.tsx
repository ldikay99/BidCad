import { type CSSProperties, type ReactNode, useState } from "react";
import { PortalContainerProvider } from "../portal.tsx";
import "../tokens.css";
import "../base.css";
import "../responsive.css";

/** Resolves once the element has finished its enter animation, so its box can be measured. */
export async function settled(element: Element): Promise<void> {
  await Promise.all(element.getAnimations().map((animation) => animation.finished.catch(() => undefined)));
}

/**
 * Test harness for the responsive components: the `.bidcad-root` scope with the real stylesheets and a
 * portal container carrying the same scope and theme, as the workbench provides.
 */
export function ResponsiveHarness({
  theme = "dark",
  style,
  children,
}: {
  theme?: "dark" | "light";
  style?: CSSProperties;
  children?: ReactNode;
}) {
  const [portal, setPortal] = useState<HTMLElement | null>(null);
  return (
    <div className="bidcad-root" data-theme={theme} {...(style === undefined ? {} : { style })}>
      <PortalContainerProvider value={portal}>{children}</PortalContainerProvider>
      <div
        ref={setPortal}
        className="bidcad-root bidcad-portal"
        data-theme={theme}
        {...(style === undefined ? {} : { style })}
      />
    </div>
  );
}
