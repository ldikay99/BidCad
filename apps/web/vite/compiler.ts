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
 * - the shared surfaces that open on demand (dialog, sheet, drawer, popover, combobox, radio group, select)
 * - the Blocks and Properties palettes and the file tabs, which change with the selection or the document a
 *   few times a second at most, never at pointer rate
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
  // The Blocks palette (a tab that is not the one shown at start) and its drop target, the Properties palette
  // (rows of fields that change with the selection, a few times per second at most) and the file tabs.
  /[\\/]workbench[\\/]src[\\/]workbench[\\/]palettes[\\/](BlocksPanel|BlockDropTarget|PropertiesPanel)\.tsx$/,
  /[\\/]workbench[\\/]src[\\/]workbench[\\/]palettes[\\/]properties[\\/]/,
  /[\\/]workbench[\\/]src[\\/]workbench[\\/]tabs[\\/]FileTabs\.tsx$/,
  // The shared surfaces that open on demand (a dialog, a sheet, a drawer, a popover, a list that drops down):
  // they render when a person opens them or picks something, never while the drawing is being worked on.
  /[\\/]ui-kit[\\/]src[\\/]components[\\/](Dialog|Sheet|Drawer|Popover|Combobox|RadioGroup|Select|OverflowMenu)\.tsx$/,
];
