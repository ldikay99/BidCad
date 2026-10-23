import { BidCadWorkbench, createEngine, createLocalHost, type EngineFactory } from "@bidcad/workbench";
import { PwaStatus } from "../../pwa/PwaStatus.tsx";
import { pwa } from "../../pwa/pwa.ts";
import { canvasOptionsFrom } from "../canvasOptions.ts";

/** Standalone mode: one local workspace, no accounts. */
const localHost = createLocalHost();
const statusSlot = <PwaStatus pwa={pwa} />;

/** The engine, with the renderer options the address asks for (`?gpu=webgl`, `?msaa=1`). */
const canvas = canvasOptionsFrom(typeof location === "undefined" ? "" : location.search);
const engine: EngineFactory = () => createEngine({ canvas });

/**
 * A full-viewport page around the embeddable workbench. The standalone app adds what an embedded
 * workbench never has: files the installed app was launched with, and install and offline controls.
 */
export function WorkbenchPage() {
  return (
    <div className="shell-page">
      <BidCadWorkbench host={localHost} launch={pwa.launch} statusSlot={statusSlot} engine={engine} />
    </div>
  );
}
