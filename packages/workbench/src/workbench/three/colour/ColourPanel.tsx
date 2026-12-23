import {
  Button,
  ColorSwatchButton,
  Field,
  IconButton,
  Input,
  parseHex,
  rgbColor,
  Select,
  Slider,
} from "@bidcad/ui-kit";
import { type FormEvent, type ReactNode, useEffect, useId, useState } from "react";
import { useStore } from "zustand";
import { type EngineSession, useEngineSession, useEngineState } from "../../../engine/index.ts";
import { useI18n } from "../../../i18n/index.ts";
import { useUi } from "../../../state/ui.ts";
import { errorText } from "../../dialogs/common/errors.ts";
import { asArray, asObject, str } from "../../dialogs/common/json.ts";
import { useEngineLoad } from "../../dialogs/common/useEngineLoad.ts";
import { useColorPickerLabels } from "../../dialogs/pickers/colorLabels.ts";
import { liveOf } from "../modeLive.ts";
import { Panel3d } from "../PanelFrame3d.tsx";
import { loadScene } from "../queries.ts";
import { hexColor } from "../swatch.ts";
import { toursOf } from "../tourData.ts";
import { AdjustSlider } from "./AdjustSlider.tsx";
import { CurveEditor } from "./CurveEditor.tsx";
import { coloursOf, lightOf } from "./colours.ts";
import {
  type Adjustment,
  COLOUR,
  type CurvePoint,
  curveOf,
  DEFAULT_COLOURS,
  FINISH,
  type Grade,
  gradeText,
  LIGHT,
  LIGHTS,
  lookAmount,
  lookOf,
  numberOf,
  SHADOWS,
  withField,
  withLook,
  withLookAmount,
} from "./grades.ts";
import { LookGrid } from "./LookGrid.tsx";

const ALL = "all";

/** Whose pictures can have colours of their own, and the names of the looks. */
async function load(session: EngineSession) {
  const [scene, tours, looks] = await Promise.all([
    loadScene(session),
    session.runCommand("model3d.tour.list", {}).then(toursOf),
    session.runCommand("render.look", {}),
  ]);
  return {
    cameras: scene.cameras,
    tours,
    looks: ["", ...asArray(asObject(looks).looks).map((l) => str(asObject(l).name))],
  };
}

function Section({ title, open, children }: { title: string; open?: boolean; children: ReactNode }) {
  const [shown, setShown] = useState(open ?? false);
  return (
    <section className="flex flex-col gap-1 border-t border-panel-border pt-1">
      <Button
        variant="ghost"
        className="justify-between"
        aria-expanded={shown}
        onClick={() => setShown(!shown)}
      >
        {title}
      </Button>
      {shown ? children : null}
    </section>
  );
}

/**
 * Light and colour of finished pictures and of the live one: what a photographer does after taking them.
 * Nothing is rendered again.
 */
export default function ColourPanel() {
  const { t } = useI18n();
  const session = useEngineSession();
  const colours = coloursOf(session);
  const labels = useColorPickerLabels();
  const state = useStore(colours.store);
  const pictures = useStore(colours.queue.store, (s) => s.pictures);
  const live = useStore(liveOf(session), (s) => s.live);
  const on3d = useEngineState((s) => s.view3d?.on ?? false);
  const { state: loaded } = useEngineLoad(load);
  const [error, setError] = useState<string | null>(null);
  const [told, setTold] = useState<string | null>(null);
  const [words, setWords] = useState("");
  const small = useUi((s) => s.smallPanels.includes("colour"));
  const setPanelSmall = useUi((s) => s.setPanelSmall);
  const wordsId = useId();
  const title = t("Colour");

  // Opened from the tools it goes on where it was; what it shows is read again.
  useEffect(() => {
    const { target, picture } = colours.store.getState();
    colours.choose(target, picture);
    return () => colours.leave();
  }, [colours]);

  const watching = state.picture === null && state.target === "";
  const settled = watching && (live?.phase === "done" || (live?.samples ?? 0) >= 8);
  // The previews of the looks are made from the live picture as soon as it shows something.
  useEffect(() => {
    if (settled) void colours.takeView().catch(() => undefined);
  }, [colours, settled]);

  if (loaded.status !== "ready" || !state.ready) {
    return (
      <Panel3d title={title}>
        <p role={loaded.status === "error" ? "alert" : "status"} className="p-3 text-text-dim">
          {loaded.status === "error" ? loaded.message : t("Loading…")}
        </p>
      </Panel3d>
    );
  }
  const { cameras, tours, looks } = loaded.data;
  const grade = state.draft ?? state.grade;
  const light = lightOf(state, pictures);
  const own = state.target !== "";
  const targetName =
    cameras.find((c) => c.handle === state.target)?.name ??
    tours.find((x) => x.handle === state.target)?.name ??
    "";

  const guarded = async (work: Promise<unknown>, done = "") => {
    setError(null);
    setTold(null);
    try {
      await work;
      if (done !== "") setTold(done);
    } catch (e) {
      setError(errorText(e));
    }
  };
  const keep = (next: Grade) => void guarded(colours.keep(next));
  const slider = (of: Adjustment) => (
    <AdjustSlider
      key={of.key}
      of={of}
      value={numberOf(grade, of.key)}
      onTry={(v) => colours.try(withField(grade, of.key, v))}
      onKeep={(v) => keep(withField(grade, of.key, v))}
    />
  );
  const curve = (points: readonly CurvePoint[]) =>
    withField(grade, "curve", points.length === 0 ? null : points.map((p) => [...p]));
  const toned = (of: Adjustment, key: keyof typeof DEFAULT_COLOURS) => {
    const text = str(grade[key], DEFAULT_COLOURS[key]);
    const rgb = rgbColor(parseHex(text) ?? { r: 128, g: 128, b: 128 });
    return (
      <div className="grid grid-cols-[1fr_auto] items-end gap-2">
        {slider(of)}
        <ColorSwatchButton
          label={
            of === SHADOWS ? t("Choose the colour of dark parts") : t("Choose the colour of bright parts")
          }
          value={rgb}
          labels={labels}
          closeLabel={t("Close")}
          onCommit={(value) => {
            if (value.kind !== "rgb") return;
            const next = withField(grade, key, hexColor([value.r / 255, value.g / 255, value.b / 255]));
            // A colour that is chosen should show.
            keep(numberOf(grade, of.key) === 0 ? withField(next, of.key, 25) : next);
          }}
        />
      </div>
    );
  };
  const automatic = async () => {
    if (light === null) return;
    const text = await colours.queue.darkroom.automatic(light, gradeText(state.grade));
    const found = text === "" ? {} : (asObject(JSON.parse(text)) as Grade);
    await colours.keep(found);
  };
  const say = (e: FormEvent) => {
    e.preventDefault();
    if (words.trim() === "") return;
    void guarded(colours.run("render.grade", { words }).then(() => setWords("")));
  };
  const amount = lookAmount(grade);

  const actions = (
    <>
      <IconButton
        icon="view-split"
        label={watching ? t("See the picture as it was made") : t("Compare before and after")}
        aria-pressed={state.compare}
        className={state.compare ? "bg-control-active" : ""}
        disabled={light === null && live === null}
        onClick={() => colours.setCompare(!state.compare)}
      />
      <IconButton
        icon={small ? "chevron-down" : "chevron-up"}
        label={small ? t("Show the whole palette") : t("Make small to see the view")}
        aria-expanded={!small}
        onClick={() => setPanelSmall("colour", !small)}
      />
    </>
  );
  const quick = (
    <div className="flex flex-wrap gap-1">
      <Button disabled={light === null} onClick={() => void guarded(automatic())}>
        {t("Automatic")}
      </Button>
      <Button
        onClick={() =>
          void guarded(
            colours.run("render.grade", { copyTo: ALL }),
            t("All the pictures have these colours now."),
          )
        }
      >
        {t("Copy to the other pictures")}
      </Button>
    </div>
  );
  const notes = (
    <>
      {error === null ? null : (
        <p role="alert" className="text-xs text-danger">
          {error}
        </p>
      )}
      {told === null ? null : (
        <p role="status" className="text-xs text-text-dim">
          {told}
        </p>
      )}
    </>
  );
  const footer = (
    <div className="flex items-center justify-between gap-2">
      <Button
        disabled={gradeText(grade) === "" && !(own && state.own)}
        onClick={() => void guarded(colours.run("render.grade", { reset: true }))}
      >
        {t("Take everything back")}
      </Button>
      <Button variant="ghost" onClick={() => session.three.setState({ panel: "render" })}>
        {t("Pictures")}
      </Button>
    </div>
  );

  if (small) {
    return (
      <Panel3d title={title} collapsed actions={actions}>
        <div className="flex flex-col gap-1 p-2">
          {slider(LIGHT[0] as Adjustment)}
          {slider(COLOUR[0] as Adjustment)}
          {quick}
          {notes}
        </div>
      </Panel3d>
    );
  }
  return (
    <Panel3d title={title} actions={actions} footer={footer}>
      <div className="flex flex-col gap-2 p-3">
        <Select
          aria-label={t("Colours of")}
          value={state.target === "" ? ALL : state.target}
          onValueChange={(v) => colours.choose(v === ALL ? "" : v)}
          options={[
            { value: ALL, label: t("3D view and all pictures") },
            ...cameras.map((c) => ({ value: c.handle, label: c.name || c.handle })),
            ...tours.map((x) => ({ value: x.handle, label: t("Video: {name}", { name: x.name }) })),
          ]}
          className="w-full"
        />
        <p className="text-xs text-text-dim">
          {own
            ? state.own
              ? t("{name} has colours of its own.", { name: targetName })
              : t("{name} has the colours of all pictures until you change them here.", { name: targetName })
            : state.others.length > 0
              ? t("Not {names}: they have colours of their own.", { names: state.others.join(", ") })
              : t("Kept in the drawing. Nothing is rendered again.")}
        </p>
        {light === null ? (
          <p role="status" className="text-xs text-text-dim">
            {!own && live !== null
              ? t("The previews come with the picture.")
              : on3d && !own
                ? t("Choose the view mode Rendered, or render a picture, to see the colours.")
                : t("Render a picture to see the colours.")}
          </p>
        ) : null}
        {quick}
        {notes}
        <Section title={t("Looks")} open>
          <LookGrid
            darkroom={colours.queue.darkroom}
            light={light}
            names={looks}
            grade={grade}
            onPick={(look) => keep(withLook(grade, look))}
          />
          {lookOf(grade) === "" ? null : (
            <Field label={t("How much of it")}>
              <Slider
                label={t("How much of it")}
                valueText={t("{n}%", { n: amount })}
                min={0}
                max={100}
                value={amount}
                onValueChange={(v) => colours.try(withLookAmount(grade, v))}
                onValueCommit={(v) => keep(withLookAmount(grade, v))}
              />
            </Field>
          )}
        </Section>
        <Section title={t("Light and contrast")} open>
          {LIGHT.map(slider)}
        </Section>
        <Section title={t("Colour")} open>
          {COLOUR.map(slider)}
        </Section>
        <Section title={t("Tones")}>
          <CurveEditor
            points={curveOf(grade)}
            onTry={(p) => colours.try(curve(p))}
            onKeep={(p) => keep(curve(p))}
          />
          {toned(SHADOWS, "shadowsColor")}
          {toned(LIGHTS, "lightsColor")}
        </Section>
        <Section title={t("Lens and film")}>{FINISH.map(slider)}</Section>
        <Section title={t("In words")}>
          <form onSubmit={say} className="flex flex-col gap-1">
            <label htmlFor={wordsId} className="text-xs text-text-dim">
              {t("What should change?")}
            </label>
            <div className="flex gap-1">
              <Input
                id={wordsId}
                value={words}
                placeholder={t("warmer, a little more contrast")}
                onChange={(e) => setWords(e.target.value)}
                className="min-w-0 flex-1"
              />
              <Button type="submit">{t("Apply")}</Button>
            </div>
          </form>
        </Section>
      </div>
    </Panel3d>
  );
}
