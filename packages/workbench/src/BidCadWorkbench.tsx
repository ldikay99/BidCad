import { useState } from "react";
import { type EngineFactory, EngineProvider } from "./engine/index.ts";
import { createLocalHost, type HostBridge, HostProvider } from "./host/index.ts";
import { BidCadScope, type WorkbenchLocale, type WorkbenchTheme } from "./scope/BidCadScope.tsx";
import { ErrorBoundary } from "./workbench/ErrorBoundary.tsx";
import { Workbench } from "./workbench/Workbench.tsx";

export interface BidCadWorkbenchProps {
  /** The embedding product's bridge; standalone mode (`createLocalHost()`) when absent. */
  host?: HostBridge | undefined;
  /** Interface language. Unset: the stored choice, or the browser's preferred language. */
  locale?: WorkbenchLocale | undefined;
  /** Colour theme. Unset: the stored choice, or the system preference. */
  theme?: WorkbenchTheme | undefined;
  /** Extra class names for the root element. */
  className?: string | undefined;
  /**
   * Creates the drawing engine; read once, on mount. Default: the engine worker of
   * `@bidcad/engine-client` (`createEngine()`). Pass `() => createEngine({ workerUrl, wasmUrl })` when
   * the host serves the worker and wasm files itself, or a fake in tests.
   */
  engine?: EngineFactory | undefined;
}

/**
 * The complete BidCad workbench as one React component. It fills its parent (give the parent a size),
 * styles only itself (everything lives under `.bidcad-root`) and has no global state.
 */
export function BidCadWorkbench({ host, locale, theme, className, engine }: BidCadWorkbenchProps) {
  const [localHost] = useState(createLocalHost);
  const bridge = host ?? localHost;
  return (
    <BidCadScope theme={theme} locale={locale} className={className}>
      <HostProvider value={bridge}>
        <ErrorBoundary scope="workbench">
          <EngineProvider host={bridge} factory={engine}>
            <Workbench />
          </EngineProvider>
        </ErrorBoundary>
      </HostProvider>
    </BidCadScope>
  );
}
