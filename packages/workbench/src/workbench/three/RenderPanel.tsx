import { Button, Checkbox, Field, IconButton, Select } from "@bidcad/ui-kit";
import { useId, useState } from "react";
import { useStore } from "zustand";
import { useShallow } from "zustand/react/shallow";
import { useEngineSession, useEngineState } from "../../engine/index.ts";
import { useI18n } from "../../i18n/index.ts";
import { useUi } from "../../state/ui.ts";
import { NumberInput } from "../dialogs/common/NumberInput.tsx";
import { useEngineLoad } from "../dialogs/common/useEngineLoad.ts";
import { coloursOf } from "./colour/colours.ts";
import { OwnSizes } from "./OwnSizes.tsx";
import { Panel3d } from "./PanelFrame3d.tsx";
import { PastPictures } from "./PastPictures.tsx";
import { PictureCard } from "./PictureCard.tsx";
import { loadScene } from "./queries.ts";
import { RenderTime } from "./RenderTime.tsx";
import { canTurn, type Quality } from "./renderFormats.ts";
import { chosenDpi, chosenPicture, MAKE_WITH, type MakeWith, renderPrefsOf } from "./renderPrefs.ts";
import { SavePictures } from "./SavePictures.tsx";
import { ShapePicker } from "./ShapePicker.tsx";
import { SizeFields } from "./SizeFields.tsx";
import { shapeName } from "./shapeLabels.ts";

const SAMPLES: Readonly<Record<Quality, number>> = { draft: 16, good: 64, best: 256 };
/** The processor's drafts: as clean as they need to be, in half the time. */
const PROCESSOR_DRAFT = 8;

const CURRENT = "";

/** Make pictures of the model: camera, shape, size and quality; several at once wait in a queue. */
export default function RenderPanel() {
  const { t } = useI18n();
  const session = useEngineSession();
  // Without a graphics processor for 3D, pictures are made by the processor too.
  const approximate = useEngineState((s) => s.view3d?.approximate ?? false);
  // Finished pictures follow the colours of the drawing from now on.
  const { queue } = coloursOf(session);
  const prefs = renderPrefsOf(session);
  const pictures = useStore(queue.store, (s) => s.pictures);
  const state = useStore(
    prefs,
    useShallow((s) => ({
      shape: s.shape,
      turned: s.turned,
      custom: s.custom,
      view: s.view,
      resolution: s.resolution,
      quality: s.quality,
      device: s.device,
      denoise: s.denoise,
      hidden: s.hidden,
      cameras: s.cameras,
      unit: s.unit,
      dpi: s.dpi,
    })),
  );
  const { state: scene } = useEngineLoad(loadScene);
  const [advanced, setAdvanced] = useState(false);
  const small = useUi((s) => s.smallPanels.includes("render"));
  const setPanelSmall = useUi((s) => s.setPanelSmall);
  const setSmall = (next: boolean) => setPanelSmall("render", next);
  const [samples, setSamples] = useState<number | null>(null);
  const samplesId = useId();
  const title = t("Render");

  if (scene.status !== "ready") {
    return (
      <Panel3d title={title} wide>
        <p role={scene.status === "error" ? "alert" : "status"} className="p-3 text-text-dim">
          {scene.status === "loading" ? t("Loading…") : scene.message}
        </p>
      </Panel3d>
    );
  }
  const names = scene.data.cameras.map((c) => c.name || c.handle);
  const choices = [
    { id: CURRENT, label: t("Current view") },
    ...scene.data.cameras.map((c) => ({ id: c.handle, label: c.name || c.handle })),
  ];
  const chosen = state.cameras.filter((id) => choices.some((c) => c.id === id));
  const { size, fits } = chosenPicture(state);
  const dpi = chosenDpi(state);
  const { quality, device, denoise, hidden } = state;
  const empty = scene.data.count === 0;
  const qualityLabels: Record<Quality, string> = { draft: t("Draft"), good: t("Good"), best: t("Best") };
  const qualityHints: Record<Quality, string> = {
    draft: t("A quick look, a little grainy."),
    good: t("Cleaner, and several times slower than a draft."),
    best: t("The cleanest picture. It can take a long time."),
  };
  const deviceLabels: Record<MakeWith, string> = {
    auto: t("Automatic"),
    card: t("Graphics card"),
    processor: t("Processor"),
  };
  const deviceHints: Record<MakeWith, string> = {
    auto: t("The graphics card when it can, the processor when it cannot."),
    card: t("Only the graphics card: a picture that it cannot make fails."),
    processor: t("Only the processor, usually slower."),
  };
  const start = () => {
    setSmall(false);
    queue.add(
      chosen.map((id) => ({
        label: choices.find((c) => c.id === id)?.label ?? id,
        dpi,
        options: {
          ...size,
          samples: samples ?? SAMPLES[quality],
          ...(samples === null && quality === "draft" ? { processorSamples: PROCESSOR_DRAFT } : {}),
          device,
          denoise,
          hidden,
          ...(id === CURRENT ? {} : { camera: id }),
        },
      })),
    );
  };
  const render = (
    <Button variant="primary" disabled={empty || chosen.length === 0 || !fits} onClick={start}>
      {chosen.length > 1 ? t("Render {n} pictures", { n: chosen.length }) : t("Render picture")}
    </Button>
  );
  const shrink = (
    <IconButton
      icon={small ? "chevron-down" : "chevron-up"}
      label={small ? t("Show all the choices") : t("Make small to see the frame")}
      aria-expanded={!small}
      onClick={() => setSmall(!small)}
    />
  );

  // Kept in sight below the choices, which are longer than a short window.
  const footer = small ? undefined : (
    <div className="flex flex-col gap-1">
      {empty ? (
        <p role="status" className="text-text-dim">
          {t("There are no 3D objects to render yet.")}
        </p>
      ) : null}
      {!empty && fits && (device === "processor" || (device === "auto" && approximate)) ? (
        <RenderTime
          width={size.width}
          height={size.height}
          samples={samples ?? (quality === "draft" ? PROCESSOR_DRAFT : SAMPLES[quality])}
          pictures={chosen.length}
        />
      ) : null}
      {render}
    </div>
  );

  return (
    <Panel3d title={title} wide collapsed={small} actions={shrink} footer={footer}>
      {small ? (
        <div className="flex flex-wrap items-center gap-2 p-2">
          <IconButton
            icon="rotate"
            label={t("Turn the shape round")}
            disabled={!canTurn(state.shape)}
            onClick={() => prefs.getState().turn()}
          />
          <p className="min-w-0 flex-1 text-xs text-text-dim">
            {t("{shape}, {w} × {h}", {
              shape: shapeName(t, state.shape, state.turned),
              w: size.width,
              h: size.height,
            })}
          </p>
          {render}
        </div>
      ) : (
        <div className="flex flex-col gap-2 p-3">
          <fieldset className="m-0 flex min-w-0 flex-col gap-1 border-0 p-0">
            <legend className="mb-1 text-xs font-semibold text-text-dim">{t("Cameras")}</legend>
            <div className="flex max-h-32 flex-col gap-1 overflow-auto">
              {choices.map((c) => (
                <Checkbox
                  key={c.id}
                  checked={chosen.includes(c.id)}
                  onCheckedChange={(v) =>
                    prefs.setState({
                      cameras: v === true ? [...chosen, c.id] : chosen.filter((x) => x !== c.id),
                    })
                  }
                >
                  {c.label}
                </Checkbox>
              ))}
            </div>
            {names.length === 0 ? (
              <p className="text-xs text-text-dim">
                {t("Keep a view as a camera to render it again later.")}
              </p>
            ) : null}
          </fieldset>
          <ShapePicker />
          <OwnSizes />
          <SizeFields />
          <Field label={t("Quality")}>
            <Select
              aria-label={t("Quality")}
              value={quality}
              onValueChange={(v) => {
                prefs.setState({ quality: v as Quality });
                setSamples(null);
              }}
              options={(Object.keys(SAMPLES) as Quality[]).map((q) => ({
                value: q,
                label: qualityLabels[q],
              }))}
              className="w-full"
            />
          </Field>
          <p className="text-xs text-text-dim">{qualityHints[quality]}</p>
          <Field label={t("Make with")}>
            <Select
              aria-label={t("Make with")}
              value={device}
              onValueChange={(v) => prefs.setState({ device: v as MakeWith })}
              options={MAKE_WITH.map((value) => ({ value, label: deviceLabels[value] }))}
              className="w-full"
            />
          </Field>
          <p className="text-xs text-text-dim">{deviceHints[device]}</p>
          <Button variant="ghost" aria-expanded={advanced} onClick={() => setAdvanced((v) => !v)}>
            {t("Advanced")}
          </Button>
          {advanced ? (
            <div className="flex flex-col gap-1">
              <Field label={t("Samples per pixel")} htmlFor={samplesId}>
                <NumberInput
                  id={samplesId}
                  integer
                  min={1}
                  max={65536}
                  value={samples ?? SAMPLES[quality]}
                  onValueChange={setSamples}
                />
              </Field>
              <Checkbox checked={denoise} onCheckedChange={(v) => prefs.setState({ denoise: v === true })}>
                {t("Clean the grain")}
              </Checkbox>
              <Checkbox checked={hidden} onCheckedChange={(v) => prefs.setState({ hidden: v === true })}>
                {t("Leave out what the 3D view hides")}
              </Checkbox>
            </div>
          ) : null}
          <SavePictures />
          {pictures.length === 0 ? null : (
            <ul aria-label={t("Pictures")} className="flex flex-col gap-2">
              {[...pictures].reverse().map((p) => (
                <PictureCard key={p.id} picture={p} />
              ))}
            </ul>
          )}
          <PastPictures />
        </div>
      )}
    </Panel3d>
  );
}
