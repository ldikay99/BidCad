import { PortalContainerProvider } from "@bidcad/ui-kit";
import { type ReactNode, useEffect, useLayoutEffect, useState } from "react";
import { I18nProvider, useDirection, useLanguage } from "../i18n/index.ts";
import { useEffectiveTheme } from "../state/theme.ts";
import { createUiStore, UiStoreContext, useUi } from "../state/ui.ts";

export type WorkbenchTheme = "dark" | "light" | "system";
export type WorkbenchLocale = "en" | "es";

export interface BidCadScopeProps {
  /** Overrides the stored theme whenever it changes. */
  theme?: WorkbenchTheme | undefined;
  /** Overrides the stored language whenever it changes. */
  locale?: WorkbenchLocale | undefined;
  /** Extra class names for the root element (size and position are the host's business). */
  className?: string | undefined;
  children: ReactNode;
}

/**
 * The boundary between BidCad and the page it lives in: owns the preferences store, the translator, the
 * root element that carries `.bidcad-root`, `data-theme`, `lang` and `dir`, and the container that menus,
 * dialogs and tooltips portal into. Everything BidCad renders sits inside one of these.
 */
export function BidCadScope({ theme, locale, className, children }: BidCadScopeProps) {
  const [store] = useState(() => createUiStore({ theme, language: locale }));

  // The host's choice, when it changes later, goes into the same store the in-app controls use.
  useEffect(() => {
    if (theme !== undefined) store.getState().setTheme(theme);
  }, [theme, store]);
  useEffect(() => {
    if (locale !== undefined) store.getState().setLanguage(locale);
  }, [locale, store]);

  return (
    <UiStoreContext value={store}>
      <I18nProvider>
        <ScopeRoot className={className}>{children}</ScopeRoot>
      </I18nProvider>
    </UiStoreContext>
  );
}

function ScopeRoot({ className, children }: { className: string | undefined; children: ReactNode }) {
  const theme = useEffectiveTheme();
  const lang = useLanguage();
  const dir = useDirection();
  const uiScale = useUi((state) => state.uiScale);
  // Created detached so the first render already has it; attached to <body> while mounted, so overlays
  // are never clipped or offset by an ancestor of the host page (overflow, transform, contain).
  const [portal] = useState(() => {
    const element = document.createElement("div");
    element.className = "bidcad-root bidcad-portal";
    return element;
  });

  useLayoutEffect(() => {
    document.body.append(portal);
    return () => portal.remove();
  }, [portal]);

  useLayoutEffect(() => {
    portal.dataset.theme = theme;
    portal.lang = lang;
    portal.dir = dir;
    // The interface scale (Options): the standard size sets no attribute.
    if (uiScale === "100") delete portal.dataset.uiScale;
    else portal.dataset.uiScale = uiScale;
  }, [portal, theme, lang, dir, uiScale]);

  return (
    <div
      className={className === undefined ? "bidcad-root" : `bidcad-root ${className}`}
      data-theme={theme}
      data-ui-scale={uiScale === "100" ? undefined : uiScale}
      lang={lang}
      dir={dir}
    >
      <PortalContainerProvider value={portal}>{children}</PortalContainerProvider>
    </div>
  );
}
