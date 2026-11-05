/** The workbench is the page at the root of the app; every other address belongs to the router. */
export function isWorkbenchPath(pathname: string): boolean {
  return pathname === "/" || pathname === "";
}
