import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { RouterProvider } from "@tanstack/react-router";
import { useState } from "react";
import { createAppRouter } from "./router.tsx";

type AppRouter = ReturnType<typeof createAppRouter>;

export interface AppProps {
  /** Supplied by tests (memory history); the app creates its own router otherwise. */
  router?: AppRouter;
}

/** Providers only: server state and routing. The workbench brings its own i18n, theme and error boundary. */
export function App({ router }: AppProps) {
  const [queryClient] = useState(() => new QueryClient());
  const [defaultRouter] = useState(() => createAppRouter());
  return (
    <QueryClientProvider client={queryClient}>
      <RouterProvider router={router ?? defaultRouter} />
    </QueryClientProvider>
  );
}
