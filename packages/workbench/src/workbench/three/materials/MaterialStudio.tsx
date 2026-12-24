import type { JsonValue } from "@bidcad/engine-client";
import { Button, Field, IconButton, Popover, Select, Slider, Toggle } from "@bidcad/ui-kit";
import { useEffect, useMemo, useState } from "react";
import { useEngineSession } from "../../../engine/index.ts";
import { useI18n } from "../../../i18n/index.ts";
import { errorText } from "../../dialogs/common/errors.ts";
import { useEngineLoad } from "../../dialogs/common/useEngineLoad.ts";
import { MaterialSwatch } from "../MaterialSwatch.tsx";
import type { Material } from "../swatch.ts";
import { LayerRow } from "./LayerRow.tsx";
import { layerNames, layersOf, loadLayerKinds, moves, whole } from "./layers.ts";
import { MaterialBall } from "./MaterialBall.tsx";

type Fields = Record<string, JsonValue>;

/** The properties of the surface under the layers. */
const SURFACE = [
  "clearcoat",
  "coatRoughness",
  "metallic",
  "sheen",
  "thin",
  "iridescence",
  "anisotropy",
] as const;

const same = (a: object, b: object) => JSON.stringify(a) === JSON.stringify(b);

/**
 * Where a material comes alive: a large picture that follows every move, its layers from the top down, looks to
 * start from, and the material as it was for comparing.
 */
export function MaterialStudio({
  material,
  looks,
  named,
  onBack,
  onChanged,
}: {
  material: Material;
  /** Materials whose layers can be taken over. */
  looks: readonly Material[];
  named: (name: string) => string;
  onBack: () => void;
  /** Something of it was changed in the drawing. */
  onChanged: () => void;
}) {
  const { t } = useI18n();
  const session = useEngineSession();
  const { state } = useEngineLoad(loadLayerKinds);
  const kinds = state.status === "ready" ? state.data : null;
  // As it was when it was opened.
  const [before] = useState(material.raw);
  const [shape, setShape] = useState<"ball" | "wall">("ball");
  const [comparing, setComparing] = useState(false);
  const [draft, setDraft] = useState<Fields | null>(null);
  const [open, setOpen] = useState<number | null>(null);
  const [dragged, setDragged] = useState<number | null>(null);
  const [choosing, setChoosing] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const layers = useMemo(() => layersOf(material.raw), [material.raw]);
  const shown = useMemo(
    () => (comparing ? before : { ...material.raw, ...draft }),
    [comparing, before, material.raw, draft],
  );
  // What was tried out ends with the answer of the engine.
  // biome-ignore lint/correctness/useExhaustiveDependencies: only the material counts
  useEffect(() => setDraft(null), [material.raw]);

  const run = async (command: string, params: Fields) => {
    setError(null);
    try {
      await session.runCommand(command, { name: material.name, ...params } as never);
      onChanged();
      return true;
    } catch (e) {
      setDraft(null);
      setError(errorText(e));
      return false;
    }
  };
  const edit = (fields: Fields) => run("material.edit", fields);
  const setLayer = (i: number, fields: Fields) => run("material.layer.set", { layer: i, ...fields });
  const draftLayer = (i: number, fields: Fields) =>
    setDraft({ layers: layers.map((l, k) => (k === i ? { ...l, ...fields } : l)) });
  const move = async (from: number, to: number) => {
    if (to < 0 || to >= layers.length || to === from) return;
    if (!(await run("material.layer.move", { layer: from, to }))) return;
    if (open === from) setOpen(to);
  };
  const names = layerNames(t);
  const surface: Record<(typeof SURFACE)[number], string> = {
    clearcoat: t("Varnish"),
    coatRoughness: t("Roughness of the varnish"),
    metallic: t("Metal"),
    sheen: t("Soft sheen of cloth"),
    thin: t("Light shines through"),
    iridescence: t("Colours that turn with the view"),
    anisotropy: t("Brushed in one direction"),
  };
  const usual = whole({});
  const value = (field: string): number => {
    const v = shown[field] ?? usual[field];
    return typeof v === "number" ? v : 0;
  };

  return (
    <div className="flex flex-col gap-2 px-2 pb-2">
      {/* The picture stays in sight while the hand is on a slider further down. */}
      <div className="sticky top-0 z-10 -mx-2 flex flex-col gap-1 border-b border-panel-border bg-panel p-2">
        <div className="flex items-center gap-1">
          <IconButton icon="chevron-left" label={t("Back to all materials")} onClick={onBack} />
          <h3 className="min-w-0 flex-1 truncate font-semibold">{named(material.name)}</h3>
          <Button disabled={same(material.raw, before)} onClick={() => void edit(whole(before))}>
            {t("Reset")}
          </Button>
        </div>
        <MaterialBall
          material={shown}
          shape={shape}
          moving={moves(layersOf(shown), kinds)}
          busy={draft !== null}
          label={t("Picture of {name}", { name: named(material.name) })}
          className="mx-auto w-[min(16rem,22vh)]"
        />
        <div className="flex flex-wrap items-center justify-center gap-1">
          <Toggle pressed={shape === "ball"} onPressedChange={() => setShape("ball")}>
            {t("Ball")}
          </Toggle>
          <Toggle pressed={shape === "wall"} onPressedChange={() => setShape("wall")}>
            {t("Wall")}
          </Toggle>
          <Toggle pressed={comparing} onPressedChange={setComparing}>
            {t("As it was")}
          </Toggle>
        </div>
      </div>
      {error === null ? null : (
        <p role="alert" className="text-xs text-danger">
          {error}
        </p>
      )}
      <section aria-label={t("Layers")} className="flex flex-col gap-1">
        <div className="flex items-center gap-1">
          <h4 className="flex-1 text-xs font-semibold text-text-dim">{t("Layers")}</h4>
          <Popover
            trigger={<Button>{t("Ready-made looks")}</Button>}
            title={t("Ready-made looks")}
            closeLabel={t("Close")}
            side="right"
            align="start"
            open={choosing}
            onOpenChange={setChoosing}
          >
            <p className="max-w-64 pb-1 text-xs text-text-dim">{t("Puts these layers on this material.")}</p>
            <ul className="grid max-h-80 w-64 grid-cols-3 gap-1 overflow-auto">
              {looks.map((look) => (
                <li key={look.name}>
                  <button
                    type="button"
                    data-look={look.name}
                    className="flex w-full cursor-default flex-col items-center gap-1 rounded-bc p-1 text-center text-xs leading-tight hover:bg-control-hover"
                    onClick={() => {
                      setChoosing(false);
                      setOpen(null);
                      void edit({ layers: look.raw.layers ?? [] });
                    }}
                  >
                    <MaterialSwatch material={look} />
                    <span className="line-clamp-2 break-words">{named(look.name)}</span>
                  </button>
                </li>
              ))}
            </ul>
          </Popover>
        </div>
        {kinds === null ? (
          <p role={state.status === "error" ? "alert" : "status"} className="text-xs text-text-dim">
            {state.status === "error" ? state.message : t("Loading…")}
          </p>
        ) : (
          <>
            <Select
              aria-label={t("Add a layer")}
              value=""
              disabled={layers.length >= kinds.most}
              onValueChange={(kind) => {
                void run("material.layer.add", { kind }).then((done) => {
                  if (done) setOpen(null);
                });
              }}
              options={[
                { value: "", label: t("Add a layer…"), disabled: true },
                // A picture comes from a file: the command that adds one makes its material.
                ...kinds.kinds
                  .filter((k) => k.kind !== "picture")
                  .map((k) => ({ value: k.kind, label: names[k.kind] ?? k.kind })),
              ]}
            />
            {layers.length === 0 ? (
              <p className="text-xs text-text-dim">
                {t("No layers yet: add one, or take a ready-made look.")}
              </p>
            ) : (
              <ol aria-label={t("Layers, the top one first")} className="flex flex-col gap-1">
                {(comparing ? layers : layersOf(shown))
                  .map((layer, i) => ({ layer, i }))
                  .reverse()
                  .map(({ layer, i }) => (
                    <LayerRow
                      key={i}
                      layer={layer}
                      kinds={kinds}
                      first={i === 0}
                      last={i === layers.length - 1}
                      open={open === i}
                      dragged={dragged === i}
                      onOpen={() => setOpen(open === i ? null : i)}
                      onDraft={(f) => draftLayer(i, f)}
                      onChange={(f) => {
                        draftLayer(i, f);
                        void setLayer(i, f);
                      }}
                      onMove={(by) => void move(i, i + by)}
                      onRemove={() => {
                        setOpen(null);
                        void run("material.layer.remove", { layer: i });
                      }}
                      onDrag={(on) => setDragged(on ? i : null)}
                      onDrop={
                        dragged === null
                          ? undefined
                          : () => {
                              void move(dragged, i);
                              setDragged(null);
                            }
                      }
                    />
                  ))}
              </ol>
            )}
          </>
        )}
      </section>
      <section aria-label={t("Surface under the layers")} className="flex flex-col gap-1">
        <h4 className="text-xs font-semibold text-text-dim">{t("Surface under the layers")}</h4>
        {SURFACE.filter((f) => f !== "coatRoughness" || value("clearcoat") > 0).map((field) => (
          <Field key={field} label={surface[field]}>
            <Slider
              label={surface[field]}
              min={field === "anisotropy" ? -100 : 0}
              max={100}
              value={Math.round(value(field) * 100)}
              onValueChange={(v) => setDraft({ [field]: v / 100 })}
              onValueCommit={(v) => void edit({ [field]: v / 100 })}
            />
          </Field>
        ))}
      </section>
    </div>
  );
}
