import { Button, cx, IconButton, Input } from "@bidcad/ui-kit";
import { type KeyboardEvent, useState } from "react";
import { useStore } from "zustand";
import { useShallow } from "zustand/react/shallow";
import { useEngineSession } from "../../engine/index.ts";
import { useI18n } from "../../i18n/index.ts";
import { cleanName, renderPrefsOf, type SavedSize, SIZE_NAME_LIMIT } from "./renderPrefs.ts";
import { ShapeDrawing } from "./ShapeDrawing.tsx";

/** Enter commits and Escape gives up; neither reaches the palette (Escape would close it). */
function field(commit: () => void, cancel: () => void) {
  return (event: KeyboardEvent<HTMLInputElement>) => {
    if (event.key !== "Enter" && event.key !== "Escape") return;
    event.preventDefault();
    event.stopPropagation();
    if (event.key === "Enter") commit();
    else cancel();
  };
}

function Row({ size, chosen }: { size: SavedSize; chosen: boolean }) {
  const { t } = useI18n();
  const prefs = renderPrefsOf(useEngineSession());
  const [draft, setDraft] = useState<string | null>(null);
  const rename = () => {
    if (draft !== null && cleanName(draft) !== "") prefs.getState().renameSize(size.id, draft);
    setDraft(null);
  };
  if (draft !== null) {
    return (
      <li className="flex items-center gap-1">
        <Input
          aria-label={t("New name of {name}", { name: size.name })}
          value={draft}
          maxLength={SIZE_NAME_LIMIT}
          autoFocus
          onChange={(e) => setDraft(e.target.value)}
          onKeyDown={field(rename, () => setDraft(null))}
        />
        <IconButton icon="check" label={t("Keep the name")} onClick={rename} />
        <IconButton icon="close" label={t("Cancel")} onClick={() => setDraft(null)} />
      </li>
    );
  }
  return (
    <li className="flex items-center gap-1">
      <button
        type="button"
        aria-pressed={chosen}
        onClick={() => prefs.getState().applySize(size.id)}
        className={cx(
          "flex min-h-(--bc-control-height) min-w-0 flex-1 cursor-default items-center gap-2 rounded-bc border px-2 text-start text-ui",
          "outline-none hover:bg-control-hover focus-visible:outline-2 focus-visible:outline-focus-ring",
          chosen ? "border-accent bg-control-active" : "border-field-border bg-field",
        )}
      >
        <ShapeDrawing shape="classic" proportion={size} />
        <span className="min-w-0 flex-1 truncate">{size.name}</span>
        <span className="shrink-0 text-xs text-text-dim">
          {t("{w} × {h}", { w: size.width, h: size.height })}
        </span>
      </button>
      <IconButton
        icon="text"
        label={t("Rename {name}", { name: size.name })}
        onClick={() => setDraft(size.name)}
      />
      <IconButton
        icon="erase"
        label={t("Delete {name}", { name: size.name })}
        onClick={() => prefs.getState().deleteSize(size.id)}
      />
    </li>
  );
}

/** The sizes the person saved: one click uses one. */
export function OwnSizes() {
  const { t } = useI18n();
  const prefs = renderPrefsOf(useEngineSession());
  const { saved, custom, shape } = useStore(
    prefs,
    useShallow((s) => ({ saved: s.saved, custom: s.custom, shape: s.shape })),
  );
  if (saved.length === 0) return null;
  return (
    <div className="flex flex-col gap-1">
      <span className="text-xs font-semibold text-text-dim">{t("My sizes")}</span>
      <ul aria-label={t("My sizes")} className="m-0 flex max-h-40 list-none flex-col gap-1 overflow-auto p-0">
        {saved.map((size) => (
          <Row
            key={size.id}
            size={size}
            chosen={shape === "custom" && custom.width === size.width && custom.height === size.height}
          />
        ))}
      </ul>
    </div>
  );
}

/** Names the size typed above and keeps it. */
export function SaveSize() {
  const { t } = useI18n();
  const prefs = renderPrefsOf(useEngineSession());
  const [name, setName] = useState("");
  const save = () => {
    if (cleanName(name) === "") return;
    prefs.getState().saveSize(name);
    setName("");
  };
  return (
    <div className="flex items-center gap-1">
      <Input
        aria-label={t("Name for this size")}
        placeholder={t("Name for this size")}
        value={name}
        maxLength={SIZE_NAME_LIMIT}
        onChange={(e) => setName(e.target.value)}
        onKeyDown={field(save, () => setName(""))}
      />
      <Button disabled={cleanName(name) === ""} onClick={save}>
        {t("Save size")}
      </Button>
    </div>
  );
}
