import type { View3dStyle } from "@bidcad/protocol";
import { cx, RadioGroup, RadioTile } from "@bidcad/ui-kit";
import { useEngineSession, useEngineState } from "../../engine/index.ts";
import { useI18n } from "../../i18n/index.ts";
import { ToolPopover } from "./ToolPopover.tsx";

const STYLES: readonly View3dStyle[] = [
  "shaded",
  "shadedEdges",
  "flat",
  "white",
  "hiddenLine",
  "wireframe",
  "xRay",
];

/** A small cube drawn the way a visual style draws the model. */
function Preview({ style }: { style: View3dStyle }) {
  const lines =
    style === "shadedEdges" || style === "hiddenLine" || style === "wireframe" || style === "xRay";
  const faces = style !== "hiddenLine" && style !== "wireframe";
  const shades: Record<string, [string, string, string]> = {
    shaded: ["fill-accent", "fill-accent/70", "fill-accent/45"],
    shadedEdges: ["fill-accent", "fill-accent/70", "fill-accent/45"],
    flat: ["fill-accent", "fill-accent", "fill-accent"],
    white: ["fill-text", "fill-text/70", "fill-text/45"],
    xRay: ["fill-accent/30", "fill-accent/20", "fill-accent/10"],
  };
  const [top, left, right] = shades[style] ?? ["fill-none", "fill-none", "fill-none"];
  const stroke = lines ? "stroke-text stroke-[1.2]" : "stroke-none";
  return (
    <svg viewBox="0 0 40 40" className="size-10" aria-hidden="true">
      <g className={cx(stroke)} strokeLinejoin="round">
        <path d="M20 5L35 13 20 21 5 13z" className={faces ? top : "fill-none"} />
        <path d="M5 13l15 8v15L5 28z" className={faces ? left : "fill-none"} />
        <path d="M35 13l-15 8v15l15-8z" className={faces ? right : "fill-none"} />
        {style === "wireframe" || style === "xRay" ? <path d="M5 28l15-8 15 8M20 20V5" fill="none" /> : null}
      </g>
    </svg>
  );
}

/** The visual style picker, with a picture of each. */
export function StylePopover() {
  const { t } = useI18n();
  const session = useEngineSession();
  const style = useEngineState((s) => s.view3d?.style ?? "shaded");
  const names: Record<View3dStyle, string> = {
    shaded: t("Shaded"),
    shadedEdges: t("Shaded with edges"),
    flat: t("Flat colours"),
    white: t("White model"),
    hiddenLine: t("Hidden lines"),
    wireframe: t("Wireframe"),
    xRay: t("X-ray"),
  };
  return (
    <ToolPopover icon="view-style" label={t("Visual style")} wide>
      {(close) => (
        <RadioGroup
          value={style}
          aria-label={t("Visual style")}
          className="grid grid-cols-3 gap-2"
          onValueChange={(value: string) => {
            void session.executeCommand("view3d.style", { style: value });
            close();
          }}
        >
          {STYLES.map((s) => (
            <RadioTile
              key={s}
              value={s}
              aria-label={names[s]}
              className="h-auto w-full flex-col gap-1 p-1 text-center text-xs leading-tight"
            >
              <Preview style={s} />
              <span aria-hidden="true">{names[s]}</span>
            </RadioTile>
          ))}
        </RadioGroup>
      )}
    </ToolPopover>
  );
}
