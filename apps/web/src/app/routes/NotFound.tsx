import { Link } from "@tanstack/react-router";
import { useI18n } from "../../i18n/index.ts";

export function NotFound() {
  const { t } = useI18n();
  return (
    <main className="flex h-dvh flex-col items-center justify-center gap-3 bg-chrome text-text">
      <p className="text-4xl font-semibold text-text-dim">404</p>
      <h1 className="text-title font-semibold">{t("Page not found")}</h1>
      <p className="text-text-dim">{t("The page you are looking for does not exist.")}</p>
      <Link to="/" className="text-accent underline hover:text-accent-hover">
        {t("Back to the workbench")}
      </Link>
    </main>
  );
}
