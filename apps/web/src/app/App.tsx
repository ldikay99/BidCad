import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { RouterProvider } from "@tanstack/react-router";
import { useState } from "react";
import { I18nProvider } from "../i18n/index.ts";
import { ErrorBoundary } from "./ErrorBoundary.tsx";
import { createAppRouter } from "./router.tsx";

type AppRouter = ReturnType<typeof createAppRouter>;

export interface AppProps {
  /** Supplied by tests (memory history); the app creates its own router otherwise. */
  router?: AppRouter;
}

/** Providers only: error boundary, i18n, server state and routing. */
export function App({ router }: AppProps) {
  const [queryClient] = useState(() => new QueryClient());
  const [defaultRouter] = useState(() => createAppRouter());
  return (
    <ErrorBoundary scope="app">
      <I18nProvider>
        <QueryClientProvider client={queryClient}>
          <RouterProvider router={router ?? defaultRouter} />
        </QueryClientProvider>
      </I18nProvider>
    </ErrorBoundary>
  );
}
