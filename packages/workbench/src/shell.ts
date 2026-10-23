// Pieces for the standalone shell (apps/web) only; not part of the embeddable public API.
export { useI18n } from "./i18n/index.ts";
export { createLaunchBuffer, type LaunchBuffer, type LaunchedFile } from "./launch.ts";
export { BidCadScope, type BidCadScopeProps } from "./scope/BidCadScope.tsx";
export { useOnline } from "./workbench/statusbar/OfflineIndicator.tsx";
