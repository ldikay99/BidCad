import { lazy, Suspense } from "react";
import { WorkbenchPage } from "./routes/WorkbenchPage.tsx";
import { isWorkbenchPath } from "./shellPath.ts";

// The router and the query client are about a third of the JavaScript the first screen would otherwise load,
// and the workbench page needs neither. They load, as one chunk, only for an address that is not the
// workbench (the 404 page today, the project and account pages once they exist).
const RoutedApp = lazy(() => import("./App.tsx").then((m) => ({ default: m.App })));

export interface ShellProps {
  /** `location.pathname` of the page. */
  pathname: string;
}

/** The standalone app's first decision: the workbench straight away, everything else through the router. */
export function Shell({ pathname }: ShellProps) {
  if (isWorkbenchPath(pathname)) return <WorkbenchPage />;
  return (
    <Suspense fallback={null}>
      <RoutedApp />
    </Suspense>
  );
}
