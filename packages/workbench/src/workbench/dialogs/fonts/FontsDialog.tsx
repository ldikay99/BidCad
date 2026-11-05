import {
  BUNDLED_FONTS,
  type EngineApi,
  localFontsAvailable,
  mapLocalFonts,
  queryLocalFonts,
  type UserFont,
  userFontLibrary,
} from "@bidcad/engine-client";
import { Button, Tabs, TabsContent, TabsList, TabsTrigger } from "@bidcad/ui-kit";
import { type DragEvent, useEffect, useRef, useState } from "react";
import { type EngineSession, useEngineSession } from "../../../engine/index.ts";
import { useI18n } from "../../../i18n/index.ts";
import { DialogFrame } from "../common/DialogFrame.tsx";
import { errorText } from "../common/errors.ts";
import { Loaded } from "../common/Loaded.tsx";
import { useEngineLoad } from "../common/useEngineLoad.ts";
import { addFontFiles } from "./addFonts.ts";
import {
  type DrawingFont,
  FONT_FILE_ACCEPT,
  type FontsStatus,
  fontState,
  fontsFromEngine,
  otherRegistered,
  sizeText,
} from "./model.ts";
import { useRefusalText } from "./words.ts";

interface FontsData {
  readonly status: FontsStatus;
  readonly user: readonly UserFont[];
}

async function loadFonts(session: EngineSession): Promise<FontsData> {
  const [status, user] = await Promise.all([session.runCommand("fonts", {}), userFontLibrary().list()]);
  return { status: fontsFromEngine(status), user };
}

/**
 * The Fonts manager: the fonts this drawing uses and what draws each one (the font itself, a bundled
 * stand-in, or a substitute when it is missing), the person's own fonts (added from this computer, kept in
 * this browser and never uploaded), the fonts installed on this computer (where the browser allows it) and
 * the bundled open fonts.
 */
export function FontsDialog({ onClose, tab }: { onClose: () => void; tab?: string | undefined }) {
  const { t } = useI18n();
  const { state, reload } = useEngineLoad(loadFonts);
  useEffect(() => userFontLibrary().subscribe(reload), [reload]);
  return (
    <Loaded
      state={state}
      frame={{
        title: t("Fonts"),
        description: t(
          "See the fonts this drawing uses, add your own fonts and use fonts installed on this computer.",
        ),
        size: "lg",
        onClose,
      }}
    >
      {(data) => <FontsForm data={data} reload={reload} onClose={onClose} tab={tab} />}
    </Loaded>
  );
}

function useFontWords() {
  const { t } = useI18n();
  return {
    use(font: DrawingFont): string {
      const styles = font.styles.join(", ");
      if (font.use === "bigFont") return t("Big font of {styles}", { styles });
      if (font.use === "mtext") return t("Multiline text formatting");
      return styles === "" ? t("Text style") : t("Text style {styles}", { styles });
    },
    state(font: DrawingFont): string {
      const s = fontState(font);
      if (s.state === "bundled") return t("Drawn with {font} (bundled)", { font: s.family });
      if (s.state === "available") return font.kind === "builtin" ? t("Built in") : t("Available");
      return t("Missing: drawn with {font}", { font: s.substitute });
    },
    kind(kind: UserFont["kind"]): string {
      if (kind === "shape") return t("Shape font");
      if (kind === "opentype") return t("OpenType");
      if (kind === "collection") return t("Font collection");
      return t("TrueType");
    },
  };
}

function FontsForm({
  data,
  reload,
  onClose,
  tab,
}: {
  data: FontsData;
  reload: () => void;
  onClose: () => void;
  tab: string | undefined;
}) {
  const { t, tp } = useI18n();
  const session = useEngineSession();
  const words = useFontWords();
  const refusal = useRefusalText();
  const chooser = useRef<HTMLInputElement>(null);
  const [view, setView] = useState(tab === "yours" || tab === "bundled" ? tab : "drawing");
  const [notice, setNotice] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);

  const engineOrFail = (): EngineApi => {
    const engine = session.engine;
    if (engine === null) throw new Error(t("The engine is not ready."));
    return engine;
  };

  const run = async (action: () => Promise<string | null>) => {
    if (busy) return;
    setBusy(true);
    try {
      setNotice(await action());
      setError(null);
    } catch (e) {
      setError(errorText(e));
    } finally {
      setBusy(false);
      reload();
    }
  };

  const addFiles = (files: readonly File[]) =>
    run(async () => {
      if (files.length === 0) return null;
      engineOrFail();
      const { added, refused } = await addFontFiles(session, files);
      if (refused.length > 0) throw new Error(refused.map(refusal).join(" "));
      return t("Fonts added: {names}.", { names: added.join(", ") });
    });

  const remove = (name: string) =>
    run(async () => {
      await userFontLibrary().remove({ execute: (id, params) => session.runCommand(id, params) }, name);
      return t("Removed {name}.", { name });
    });

  const shareInstalledFonts = () =>
    run(async () => {
      const engine = engineOrFail();
      // Asked from the click: the browser shows its permission prompt the first time.
      const installed = await queryLocalFonts();
      if (installed.length === 0) return t("The browser did not share the fonts installed on this computer.");
      const wanted = data.status.drawing.filter((f) => fontState(f).state === "missing").map((f) => f.name);
      const mapped = await mapLocalFonts(engine, wanted, installed);
      if (mapped.size === 0) return t("None of the missing fonts is installed on this computer.");
      return t("Using installed fonts: {names}.", {
        names: [...mapped].map(([from, to]) => `${from} → ${to}`).join(", "),
      });
    });

  const onDragOver = (event: DragEvent) => {
    if (!event.dataTransfer.types.includes("Files")) return;
    // The drop itself is taken by the workbench's font drop handler, which adds font files to the library.
    event.preventDefault();
    event.dataTransfer.dropEffect = "copy";
  };

  const others = otherRegistered(data.status.registered, data.user);
  const missing = data.status.drawing.filter((f) => fontState(f).state === "missing");

  const addButton = (
    <Button disabled={busy} onClick={() => chooser.current?.click()}>
      {t("Add Fonts...")}
    </Button>
  );

  return (
    <DialogFrame
      title={t("Fonts")}
      description={t(
        "See the fonts this drawing uses, add your own fonts and use fonts installed on this computer.",
      )}
      size="lg"
      bodyClassName="h-[520px] max-h-[82vh] px-5 py-4"
      closeOnly
      onClose={onClose}
      onApply={async () => undefined}
    >
      <input
        ref={chooser}
        type="file"
        multiple
        accept={FONT_FILE_ACCEPT}
        hidden
        aria-label={t("Font files")}
        onChange={(event) => {
          const files = [...(event.target.files ?? [])];
          event.target.value = "";
          void addFiles(files);
        }}
      />
      {/* biome-ignore lint/a11y/noStaticElementInteractions: font files can be dropped here (Add Fonts... is the keyboard path). */}
      <div className="flex min-h-0 flex-1 flex-col" data-testid="fonts-drop" onDragOver={onDragOver}>
        <Tabs value={view} onValueChange={setView} className="flex min-h-0 flex-1 flex-col">
          <TabsList>
            <TabsTrigger value="drawing">{t("This Drawing")}</TabsTrigger>
            <TabsTrigger value="yours">{t("Your Fonts")}</TabsTrigger>
            <TabsTrigger value="bundled">{t("Bundled")}</TabsTrigger>
          </TabsList>

          <TabsContent value="drawing" className="flex min-h-0 flex-1 flex-col gap-2 pt-3">
            <p className="text-ui text-text-dim">
              {missing.length === 0
                ? t("Every font this drawing uses is available.")
                : tp(
                    "{n} font is missing: add it to draw the text as it was designed.|{n} fonts are missing: add them to draw the text as it was designed.",
                    missing.length,
                  )}
            </p>
            <ul
              aria-label={t("Fonts this drawing uses")}
              className="m-0 min-h-24 flex-1 list-none overflow-auto rounded-bc border border-field-border bg-field p-2"
            >
              {data.status.drawing.length === 0 ? (
                <li className="text-text-dim">{t("This drawing names no fonts.")}</li>
              ) : (
                data.status.drawing.map((font) => {
                  const state = fontState(font).state;
                  return (
                    <li
                      key={`${font.use}:${font.name}`}
                      data-font={font.name}
                      data-state={state}
                      className="grid grid-cols-1 items-baseline gap-x-3 border-b border-panel-border py-1 last:border-b-0 sm:grid-cols-[minmax(8rem,1fr)_minmax(8rem,1fr)_auto]"
                    >
                      <span className="truncate font-mono">{font.name}</span>
                      <span className="truncate text-ui text-text-dim">{words.use(font)}</span>
                      <span className={state === "missing" ? "text-ui text-danger" : "text-ui"}>
                        {words.state(font)}
                      </span>
                    </li>
                  );
                })
              )}
            </ul>
            <div className="flex flex-wrap gap-2">
              {addButton}
              {localFontsAvailable() ? (
                <Button disabled={busy} onClick={() => void shareInstalledFonts()}>
                  {t("Use Installed Fonts")}
                </Button>
              ) : null}
            </div>
          </TabsContent>

          <TabsContent value="yours" className="flex min-h-0 flex-1 flex-col gap-2 pt-3">
            <p className="text-ui text-text-dim">
              {t(
                "Your fonts stay in this browser and are never uploaded. Drop font files here or use Add Fonts.",
              )}
            </p>
            <ul
              aria-label={t("Your fonts")}
              className="m-0 min-h-24 flex-1 list-none overflow-auto rounded-bc border border-field-border bg-field p-2"
            >
              {data.user.length === 0 && others.length === 0 ? (
                <li className="text-text-dim">{t("No fonts added yet.")}</li>
              ) : null}
              {data.user.map((font) => (
                <li
                  key={font.name}
                  data-font={font.name}
                  className="grid grid-cols-[1fr_auto] items-center gap-x-3 border-b border-panel-border py-1 last:border-b-0 sm:grid-cols-[minmax(8rem,1fr)_10rem_auto]"
                >
                  <span className="truncate font-mono">{font.name}</span>
                  <span className="hidden text-ui text-text-dim sm:inline">
                    {words.kind(font.kind)} · {sizeText(font.size)}
                  </span>
                  <Button disabled={busy} onClick={() => void remove(font.name)}>
                    {t("Remove")}
                  </Button>
                </li>
              ))}
              {others.map((font) => (
                <li key={`installed:${font.name}`} className="grid grid-cols-[1fr_auto] gap-x-3 py-1">
                  <span className="truncate font-mono">{font.name}</span>
                  <span className="text-ui text-text-dim">{t("Installed on this computer")}</span>
                </li>
              ))}
            </ul>
            <div className="flex flex-wrap gap-2">{addButton}</div>
          </TabsContent>

          <TabsContent value="bundled" className="flex min-h-0 flex-1 flex-col gap-2 pt-3">
            <p className="text-ui text-text-dim">
              {t(
                "Open fonts that come with BidCad. They stand in for common fonts with the same widths or look.",
              )}
            </p>
            <ul
              aria-label={t("Bundled fonts")}
              className="m-0 min-h-24 flex-1 list-none overflow-auto rounded-bc border border-field-border bg-field p-2"
            >
              <li className="grid grid-cols-1 gap-x-3 border-b border-panel-border py-1 sm:grid-cols-[minmax(8rem,1fr)_2fr]">
                <span className="truncate">{data.status.stroke}</span>
                <span className="text-ui text-text-dim">
                  {t("Built-in single-stroke font: draws shape fonts that are missing")}
                </span>
              </li>
              {BUNDLED_FONTS.families.map((f) => (
                <li
                  key={f.family}
                  className="grid grid-cols-1 gap-x-3 border-b border-panel-border py-1 last:border-b-0 sm:grid-cols-[minmax(8rem,1fr)_2fr]"
                >
                  <span className="truncate">{f.family}</span>
                  <span className="truncate text-ui text-text-dim">
                    {t("Stands in for {names}", { names: f.aliases.slice(2, 5).join(", ") })}
                  </span>
                </li>
              ))}
            </ul>
          </TabsContent>
        </Tabs>
      </div>
      {notice === null ? null : (
        <p role="status" className="text-ui text-text-dim">
          {notice}
        </p>
      )}
      {error === null ? null : (
        <p role="alert" className="text-ui text-danger">
          {error}
        </p>
      )}
    </DialogFrame>
  );
}
