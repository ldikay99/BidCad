import { canChooseFolder, chooseFolder, downloadFiles, packFiles, saveToFolder } from "@bidcad/engine-client";
import { Button, Field, Input } from "@bidcad/ui-kit";
import { useId, useMemo, useState } from "react";
import { useStore } from "zustand";
import { useShallow } from "zustand/react/shallow";
import { activeDocument, useEngineSession, useEngineState } from "../../engine/index.ts";
import { useI18n } from "../../i18n/index.ts";
import { errorText } from "../dialogs/common/errors.ts";
import { lookName, lookOf, textGrade } from "./colour/grades.ts";
import { EXTENSIONS, hasQuality } from "./fileTypes.ts";
import { fileName, NAME_PARTS, type NamePart, PATTERN_LIMIT, pictureNames } from "./pictureNames.ts";
import type { Size } from "./renderFormats.ts";
import { renderPrefsOf } from "./renderPrefs.ts";
import { type RenderPicture, renderQueueOf } from "./renderQueue.ts";

/** How large a picture is on paper. */
export function PrintedSize({ size, dpi }: { size: Size; dpi: number }) {
  const { t, locale } = useI18n();
  const inches = useStore(renderPrefsOf(useEngineSession()), (s) => s.unit === "in");
  const length = (pixels: number) =>
    new Intl.NumberFormat(locale, { maximumFractionDigits: 1 }).format((pixels / dpi) * (inches ? 1 : 2.54));
  const values = { w: length(size.width), h: length(size.height), n: dpi };
  return (
    <p className="text-xs text-text-dim">
      {inches ? t("{w} × {h} in on paper, {n} dpi", values) : t("{w} × {h} cm on paper, {n} dpi", values)}
    </p>
  );
}

const finished = (pictures: readonly RenderPicture[]) => pictures.filter((p) => p.result !== null);

/** The name of the file of every finished picture. */
export function usePictureNames(): ReadonlyMap<number, string> {
  const { t } = useI18n();
  const session = useEngineSession();
  const pictures = useStore(renderQueueOf(session).store, (s) => s.pictures);
  const pattern = useStore(renderPrefsOf(session), (s) => s.names);
  const title = useEngineState((s) => activeDocument(s)?.title ?? "");
  return useMemo(() => {
    const all = finished(pictures);
    const names = pictureNames(
      pattern,
      title,
      all.map((p) => {
        const look = lookOf(textGrade(p.grade));
        return {
          camera: p.label,
          width: p.result?.width ?? 0,
          height: p.result?.height ?? 0,
          look: look === "" ? "" : lookName(t, look),
        };
      }),
    );
    return new Map(all.map((p, i) => [p.id, names[i] ?? "picture"]));
  }, [pictures, pattern, title, t]);
}

/** How the files are called, and all of them saved at once. */
export function SavePictures() {
  const { t } = useI18n();
  const session = useEngineSession();
  const queue = renderQueueOf(session);
  const prefs = renderPrefsOf(session);
  const all = finished(useStore(queue.store, (s) => s.pictures));
  const names = usePictureNames();
  const o = useStore(
    prefs,
    useShallow((s) => ({
      names: s.names,
      type: s.fileType,
      jpegQuality: s.jpegQuality,
      webpQuality: s.webpQuality,
      transparent: s.transparent,
    })),
  );
  const id = useId();
  const [open, setOpen] = useState(false);
  const [said, setSaid] = useState<{ text: string; bad: boolean } | null>(null);
  const [busy, setBusy] = useState(false);
  if (all.length === 0) return null;
  const parts: Record<NamePart, string> = {
    drawing: t("Drawing"),
    camera: t("Camera"),
    number: t("Number"),
    date: t("Date"),
    size: t("Size"),
    look: t("Look"),
  };
  const save = async (folderToo: boolean) => {
    setBusy(true);
    setSaid(null);
    try {
      // Browsers only ask for a folder right after the click.
      const folder = folderToo ? await chooseFolder() : null;
      if (folderToo && folder === null) return;
      const files = [];
      for (const p of all) {
        const quality = o.type === "webp" ? o.webpQuality : o.jpegQuality;
        const type = o.type === "png16" && p.kept === null ? "png" : o.type;
        const file = await queue.file(
          p,
          type,
          hasQuality(type) ? quality : 100,
          o.transparent && type !== "jpeg",
        );
        const name = `${names.get(p.id) ?? "picture"}.${EXTENSIONS[type]}`;
        files.push({ name, mime: file.type, bytes: new Uint8Array(await file.arrayBuffer()) });
      }
      const title = activeDocument(session.store.getState())?.title ?? "";
      if (folder !== null) await saveToFolder(folder, files);
      else downloadFiles([packFiles(files, fileName(title) || "pictures")]);
      setSaid({
        bad: false,
        text:
          folder === null
            ? t("Saved {n} pictures.", { n: files.length })
            : t("Saved {n} pictures in {folder}.", { n: files.length, folder: folder.name }),
      });
    } catch (e) {
      setSaid({ bad: true, text: t("The pictures could not be saved: {reason}", { reason: errorText(e) }) });
    } finally {
      setBusy(false);
    }
  };
  const example = [...names.values()].at(-1) ?? "";
  return (
    <div className="flex flex-col gap-1">
      <div className="flex flex-wrap gap-1">
        {all.length > 1 ? (
          <>
            <Button disabled={busy} onClick={() => void save(false)}>
              {t("Download all {n}", { n: all.length })}
            </Button>
            {canChooseFolder() ? (
              <Button disabled={busy} onClick={() => void save(true)}>
                {t("Save all in a folder")}
              </Button>
            ) : null}
          </>
        ) : null}
        <Button variant="ghost" aria-expanded={open} onClick={() => setOpen((v) => !v)}>
          {t("Names of the files")}
        </Button>
      </div>
      {said === null ? null : (
        <p
          role={said.bad ? "alert" : "status"}
          className={said.bad ? "text-xs text-danger" : "text-xs text-text-dim"}
        >
          {said.text}
        </p>
      )}
      {open ? (
        <div className="flex flex-col gap-1">
          <Field label={t("Pattern")} htmlFor={id}>
            <Input
              id={id}
              value={o.names}
              maxLength={PATTERN_LIMIT}
              onChange={(e) => prefs.setState({ names: e.target.value })}
            />
          </Field>
          <fieldset
            aria-label={t("Add to the pattern")}
            className="m-0 flex min-w-0 flex-wrap gap-1 border-0 p-0"
          >
            {NAME_PARTS.map((part) => (
              <Button
                key={part}
                variant="ghost"
                disabled={o.names.length + part.length + 3 > PATTERN_LIMIT}
                onClick={() => prefs.setState({ names: `${o.names} {${part}}`.trimStart() })}
              >
                {parts[part]}
              </Button>
            ))}
          </fieldset>
          <p className="text-xs break-words text-text-dim">
            {t("For example: {name}", { name: `${example}.${EXTENSIONS[o.type]}` })}
          </p>
        </div>
      ) : null}
    </div>
  );
}
