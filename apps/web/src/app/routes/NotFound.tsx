import { BidCadScope, useI18n } from "@bidcad/workbench/shell";
import { Link } from "@tanstack/react-router";

export function NotFound() {
  return (
    <div className="shell-page">
      <BidCadScope>
        <NotFoundContent />
      </BidCadScope>
    </div>
  );
}

function NotFoundContent() {
  const { t } = useI18n();
  return (
    <main className="shell-not-found">
      <p className="shell-not-found-code">404</p>
      <h1 className="shell-not-found-title">{t("Page not found")}</h1>
      <p className="shell-not-found-text">{t("The page you are looking for does not exist.")}</p>
      <Link to="/" className="shell-not-found-link">
        {t("Back to the workbench")}
      </Link>
    </main>
  );
}
