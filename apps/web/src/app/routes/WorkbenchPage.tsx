import { BidCadWorkbench, createLocalHost } from "@bidcad/workbench";

/** Standalone mode: one local workspace, no accounts. */
const localHost = createLocalHost();

/** A full-viewport page around the embeddable workbench. */
export function WorkbenchPage() {
  return (
    <div className="shell-page">
      <BidCadWorkbench host={localHost} />
    </div>
  );
}
