import { Button } from "@bidcad/ui-kit";
import { Component, type ErrorInfo, type ReactNode } from "react";
import { useI18n } from "../i18n/index.ts";

export type ErrorScope = "app" | "panel";

interface ErrorBoundaryProps {
  children: ReactNode;
  /** `app` shows a full-page fallback with Reload; `panel` fills only its own region with Retry. */
  scope?: ErrorScope;
}

interface ErrorBoundaryState {
  error: Error | null;
  componentStack: string;
}

/** The one class component in the app: React only supports error boundaries as classes. */
export class ErrorBoundary extends Component<ErrorBoundaryProps, ErrorBoundaryState> {
  override state: ErrorBoundaryState = { error: null, componentStack: "" };

  static getDerivedStateFromError(error: Error): Partial<ErrorBoundaryState> {
    return { error };
  }

  override componentDidCatch(_error: Error, info: ErrorInfo): void {
    this.setState({ componentStack: info.componentStack ?? "" });
  }

  private readonly reset = () => {
    this.setState({ error: null, componentStack: "" });
  };

  override render(): ReactNode {
    const { error, componentStack } = this.state;
    if (error === null) return this.props.children;
    return (
      <ErrorFallback
        scope={this.props.scope ?? "panel"}
        details={`${error.name}: ${error.message}\n${error.stack ?? ""}\n${componentStack}`.trim()}
        onRetry={this.reset}
      />
    );
  }
}

interface ErrorFallbackProps {
  scope: ErrorScope;
  /** Error text and stacks for the "Copy details" button. Never contains drawing data. */
  details: string;
  onRetry: () => void;
}

function ErrorFallback({ scope, details, onRetry }: ErrorFallbackProps) {
  const { t } = useI18n();

  async function handleCopy() {
    try {
      await navigator.clipboard.writeText(details);
    } catch {
      // Clipboard access can be denied; the details stay visible in the console of the browser.
    }
  }

  return (
    <div
      role="alert"
      className={
        scope === "app"
          ? "flex h-dvh flex-col items-center justify-center gap-4 bg-chrome p-6 text-text"
          : "flex size-full flex-col items-center justify-center gap-3 bg-panel p-4 text-text"
      }
    >
      <h2 className="text-title font-semibold">{t("Something went wrong")}</h2>
      <p className="max-w-md text-center text-text-dim">
        {t("An unexpected error stopped this part of the interface.")}
      </p>
      <div className="flex gap-3">
        {scope === "app" ? (
          <Button variant="primary" onClick={() => location.reload()}>
            {t("Reload")}
          </Button>
        ) : (
          <Button variant="primary" onClick={onRetry}>
            {t("Retry")}
          </Button>
        )}
        <Button onClick={handleCopy}>{t("Copy details")}</Button>
      </div>
    </div>
  );
}
