/**
 * Where the React Compiler does not run.
 *
 * The compiler wraps every component's and hook's output in cache checks, which makes the shipped JavaScript
 * about a third larger. It pays where a component re-renders while the user works: the palettes, the canvas
 * host and its pointer-rate tooltips, the command line, the status bar, the tabs, the shared controls. It
 * gains nothing for code that is loaded or shown only on demand and re-renders only when a person types
 * into it or opens it:
 *
 * - every dialog (`workbench/dialogs`, loaded on first open) and the dialog-like prompts of `engine/`
 * - the onboarding tour, the sample cards and the start page (a screen that is built once and replaced by the drawing)
 * - pop-up menus and the right-click menus, the grip and selection-cycling menus, the in-place text editor
 * - the colour picker
 *
 * Excluded code works as written (the compiler only adds memoisation); a component that needs the compiler
 * for correctness is a bug. The patterns are matched against the absolute file name, so they hold for the
 * sources of the workspace packages as well as for `apps/web`. Measured in docs/performance.md.
 */
export const compilerSkips: readonly RegExp[] = [
  /[\\/]node_modules[\\/]/,
  /[\\/]workbench[\\/]src[\\/]workbench[\\/]dialogs[\\/]/,
  /[\\/]workbench[\\/]src[\\/]workbench[\\/]onboarding[\\/]/,
  /[\\/]workbench[\\/]src[\\/]workbench[\\/]contextmenu[\\/]/,
  /[\\/]workbench[\\/]src[\\/]workbench[\\/]menus[\\/]MenuPanel\.tsx$/,
  /[\\/]workbench[\\/]src[\\/]workbench[\\/]tabs[\\/](DrawingsMenu|StartPage)\.tsx$/,
  /[\\/]workbench[\\/]src[\\/]workbench[\\/]canvas[\\/](GripMenu|CyclingMenu|MTextEditor)\.tsx$/,
  /[\\/]workbench[\\/]src[\\/]engine[\\/](SaveAsDialog|CloseDrawingDialog|RecoveryBanner|Notices)\.tsx$/,
  /[\\/]ui-kit[\\/]src[\\/]color[\\/]/,
  /[\\/]ui-kit[\\/]src[\\/]components[\\/]ContextMenu\.tsx$/,
];
