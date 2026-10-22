import {
  createRootRoute,
  createRoute,
  createRouter,
  Outlet,
  type RouterHistory,
} from "@tanstack/react-router";
import { NotFound } from "./routes/NotFound.tsx";
import { WorkbenchPage } from "./routes/WorkbenchPage.tsx";

const rootRoute = createRootRoute({
  component: Outlet,
  notFoundComponent: NotFound,
});

const workbenchRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: "/",
  component: WorkbenchPage,
});

const routeTree = rootRoute.addChildren([workbenchRoute]);

export function createAppRouter(history?: RouterHistory) {
  return createRouter(history === undefined ? { routeTree } : { routeTree, history });
}

declare module "@tanstack/react-router" {
  interface Register {
    router: ReturnType<typeof createAppRouter>;
  }
}
