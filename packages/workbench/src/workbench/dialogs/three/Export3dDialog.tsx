import {
  canChooseFolder,
  chooseFolder,
  downloadFiles,
  type Export3dFormat,
  export3d,
  packFiles,
  saveToFolder,
} from "@bidcad/engine-client";
import { Field, Radio, RadioGroup, Select } from "@bidcad/ui-kit";
import { useState } from "react";
import { activeDocument, useEngineSession, useEngineState } from "../../../engine/index.ts";
import { useI18n } from "../../../i18n/index.ts";
import { useBuildingNotice } from "../../three/storeys/BuildingNotice.tsx";
import { DialogFrame } from "../common/DialogFrame.tsx";

/** Saves the 3D model as a file other programs open. */
export function Export3dDialog({ onClose }: { onClose: () => void }) {
  const { t, tp } = useI18n();
  const session = useEngineSession();
  const selected = useEngineState((s) => s.selection.length);
  const title = useEngineState((s) => activeDocument(s)?.title ?? "model");
  const [format, setFormat] = useState<Export3dFormat>("glb");
  const [what, setWhat] = useState<"all" | "selection">("all");
  const [where, setWhere] = useState<"download" | "folder">("download");
  const [problems, setProblems] = useState<readonly string[]>([]);
  const [done, setDone] = useState<string | null>(null);
  const building = useBuildingNotice(onClose);
  const stem = title.replace(/\.[^.]*$/, "") || "model";
  const about: Record<Export3dFormat, string> = {
    glb: t("One file that web viewers, games and most 3D programs open."),
    blender: t("Two files. Keep them in one folder, then run: blender -P {name}.py", { name: stem }),
    obj: t("A widely read model with its materials and pictures."),
    stl: t("The shape only, for 3D printing."),
  };

  const apply = async () => {
    const engine = session.engine;
    if (engine === null) return;
    setDone(null);
    setProblems([]);
    // Browsers only ask for a folder right after the click.
    const folder = where === "folder" ? await chooseFolder() : null;
    if (where === "folder" && folder === null) throw new Error(t("No folder was chosen."));
    const result = await export3d(engine, {
      format,
      ...(what === "selection" ? { selection: true } : {}),
    });
    const files = result.files.map((f) => ({ ...f, name: f.name.replace(/^model(?=\.)/, stem) }));
    if (folder !== null) await saveToFolder(folder, files);
    else downloadFiles([packFiles(files, stem)]);
    setProblems(result.problems.map((p) => `${p.handle}: ${p.message}`));
    setDone(result.message);
  };

  return (
    <DialogFrame
      title={t("Export 3D")}
      description={t("Save the 3D model for another program.")}
      size="sm"
      onClose={onClose}
      onApply={apply}
      showApply={!building.open}
      disabled={building.waiting}
      notice={building.notice}
      {...(building.open ? { okLabel: t("Export anyway") } : {})}
    >
      <Field label={t("Format")}>
        <Select
          aria-label={t("Format")}
          value={format}
          onValueChange={(v) => setFormat(v as Export3dFormat)}
          options={[
            { value: "glb", label: "GLB" },
            { value: "blender", label: "Blender" },
            { value: "obj", label: "OBJ" },
            { value: "stl", label: "STL" },
          ]}
        />
      </Field>
      <p className="text-text-dim">{about[format]}</p>
      <RadioGroup
        aria-label={t("Objects to export")}
        value={what}
        onValueChange={(v) => setWhat(v as typeof what)}
      >
        <Radio value="all">{t("The whole model")}</Radio>
        <Radio value="selection" disabled={selected === 0}>
          {selected === 0
            ? t("Selected objects (nothing is selected)")
            : tp("The {n} selected object|The {n} selected objects", selected)}
        </Radio>
      </RadioGroup>
      {canChooseFolder() ? (
        <RadioGroup
          aria-label={t("Where to save")}
          value={where}
          onValueChange={(v) => setWhere(v as typeof where)}
        >
          <Radio value="download">{t("Download")}</Radio>
          <Radio value="folder">{t("Save to a folder")}</Radio>
        </RadioGroup>
      ) : null}
      {done === null ? null : (
        <p role="status" className="text-text-dim">
          {done}
        </p>
      )}
      {problems.length === 0 ? null : (
        <ul aria-label={t("Objects left out")} className="max-h-32 list-disc overflow-auto ps-4 text-warn">
          {problems.map((p) => (
            <li key={p}>{p}</li>
          ))}
        </ul>
      )}
    </DialogFrame>
  );
}
