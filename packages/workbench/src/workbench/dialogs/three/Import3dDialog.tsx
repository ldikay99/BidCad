import { type ImportFile, import3d } from "@bidcad/engine-client";
import { Button, Field, Select } from "@bidcad/ui-kit";
import { useId, useRef, useState } from "react";
import { useEngineSession } from "../../../engine/index.ts";
import { useI18n } from "../../../i18n/index.ts";
import { DialogFrame } from "../common/DialogFrame.tsx";
import { type Extents, modelExtents } from "./modelBounds.ts";

export type Unit = "mm" | "cm" | "m" | "in" | "ft";
const METRES: Record<Unit, number> = { mm: 0.001, cm: 0.01, m: 1, in: 0.0254, ft: 0.3048 };
const MODEL = /\.(glb|gltf|obj|stl)$/i;

/** What a file of this kind, this large, was most likely made in. */
export function guessUnits(name: string, size: Extents | null): { unit: Unit; up: "y" | "z" } {
  const stl = /\.stl$/i.test(name);
  const up = stl ? "z" : "y";
  if (/\.(glb|gltf)$/i.test(name) || size === null) return { unit: stl ? "mm" : "m", up };
  const longest = Math.max(...size);
  return { unit: longest > 500 ? "mm" : longest > 30 ? "cm" : stl && longest > 3 ? "mm" : "m", up };
}

/** Puts a 3D file into the drawing: its size is shown first, then the person clicks where it goes. */
export function Import3dDialog({ onClose }: { onClose: () => void }) {
  const { t, locale } = useI18n();
  const session = useEngineSession();
  const input = useRef<HTMLInputElement>(null);
  const [files, setFiles] = useState<readonly File[]>([]);
  const [size, setSize] = useState<Extents | null>(null);
  const [unit, setUnit] = useState<Unit>("m");
  const [up, setUp] = useState<"y" | "z">("y");
  const [reading, setReading] = useState(false);
  const unitId = useId();
  const model = files.find((f) => MODEL.test(f.name));
  const number = new Intl.NumberFormat(locale, { maximumFractionDigits: 3 });

  const choose = async (list: readonly File[]) => {
    setFiles(list);
    setSize(null);
    const file = list.find((f) => MODEL.test(f.name));
    if (file === undefined) return;
    setReading(true);
    const read = await modelExtents(file.name, await file.arrayBuffer());
    setReading(false);
    setSize(read);
    const guess = guessUnits(file.name, read);
    setUnit(guess.unit);
    setUp(guess.up);
  };

  const apply = async () => {
    const engine = session.engine;
    if (engine === null) return;
    const read: ImportFile[] = await Promise.all(
      files.map(async (f) => ({ name: f.name, bytes: await f.arrayBuffer() })),
    );
    await import3d(engine, read, { unit, up });
  };

  // Width, depth and height, with the axis that points up last.
  const shown = size === null ? null : up === "y" ? [size[0], size[2], size[1]] : [size[0], size[1], size[2]];

  return (
    <DialogFrame
      title={t("Import 3D")}
      description={t("Put a 3D model from a file into the drawing.")}
      size="sm"
      onClose={onClose}
      onApply={apply}
      showApply={false}
      disabled={model === undefined}
    >
      <input
        ref={input}
        type="file"
        multiple
        hidden
        accept=".glb,.gltf,.obj,.stl,.mtl,.bin,.png,.jpg,.jpeg"
        data-testid="import3d-file"
        onChange={(e) => void choose([...(e.target.files ?? [])])}
      />
      <div className="flex items-center gap-2">
        <Button onClick={() => input.current?.click()}>{t("Choose files…")}</Button>
        <span className="min-w-0 truncate text-text-dim">{model?.name ?? t("GLB, glTF, OBJ or STL")}</span>
      </div>
      {files.length > 0 && model === undefined ? (
        <p role="alert" className="text-danger">
          {t("Choose a GLB, glTF, OBJ or STL file.")}
        </p>
      ) : null}
      {model === undefined ? null : (
        <>
          <Field label={t("The file's units")} htmlFor={unitId}>
            <Select
              aria-label={t("The file's units")}
              value={unit}
              onValueChange={(v) => setUnit(v as Unit)}
              options={[
                { value: "mm", label: t("Millimetres") },
                { value: "cm", label: t("Centimetres") },
                { value: "m", label: t("Metres") },
                { value: "in", label: t("Inches") },
                { value: "ft", label: t("Feet") },
              ]}
            />
          </Field>
          <Field label={t("Which way is up")}>
            <Select
              aria-label={t("Which way is up")}
              value={up}
              onValueChange={(v) => setUp(v as "y" | "z")}
              options={[
                { value: "y", label: t("Y axis") },
                { value: "z", label: t("Z axis") },
              ]}
            />
          </Field>
          <p role="status" className="text-text-dim">
            {reading
              ? t("Reading the file…")
              : shown === null
                ? t("The size cannot be shown before inserting.")
                : t("Size: {w} × {d} × {h} m", {
                    w: number.format((shown[0] ?? 0) * METRES[unit]),
                    d: number.format((shown[1] ?? 0) * METRES[unit]),
                    h: number.format((shown[2] ?? 0) * METRES[unit]),
                  })}
          </p>
          <p className="text-text-dim">{t("After OK, click in the drawing where it goes.")}</p>
        </>
      )}
    </DialogFrame>
  );
}
