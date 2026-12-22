import type { LayerInfo } from "@bidcad/engine-client";
import { Button, cx, Icon, IconButton, Input, Popover } from "@bidcad/ui-kit";
import { type FormEvent, useState } from "react";
import { useEngineSession } from "../../../engine/index.ts";
import { useI18n } from "../../../i18n/index.ts";
import { visibilityPlan } from "./switches.ts";
import { availableViews, type ViewId, viewShows } from "./views.ts";

interface ViewsMenuProps {
  layers: readonly LayerInfo[];
  /** One `layer.apply` for a ready-made view. */
  onApply: (set: ReturnType<typeof visibilityPlan>) => Promise<unknown>;
  /** The layer state commands. */
  onCommand: (id: string, params: { name: string }) => Promise<boolean>;
  /** Swaps what is shown and hidden: listed here where the toolbar has no room for it. */
  onInvert?: () => void;
}

/**
 * The ways of seeing the drawing: ready-made ones built from the groups its layer names make, and the
 * layer states saved in the drawing itself.
 */
export function ViewsMenu({ layers, onApply, onCommand, onInvert }: ViewsMenuProps) {
  const { t } = useI18n();
  const session = useEngineSession();
  const [open, setOpen] = useState(false);
  const [states, setStates] = useState<readonly string[] | null>(null);
  const [name, setName] = useState("");

  const words: Readonly<Record<ViewId, readonly [label: string, hint: string]>> = {
    everything: [t("Everything"), t("All layers on and thawed")],
    clean: [t("Clean plan"), t("Without notes, services or 3D")],
    electrical: [t("Electrical"), t("Over the architecture")],
    plumbing: [t("Plumbing"), t("Over the architecture")],
    mechanical: [t("Mechanical"), t("Over the architecture")],
    model3d: [t("3D only"), t("The 3D model layers")],
    plan: [t("Plan only"), t("Everything but the 3D model")],
  };

  const load = async () => {
    try {
      const value = (await session.runCommand("layerstate.list", {})) as {
        states?: { name: string }[];
      } | null;
      setStates(value?.states?.map((state) => state.name) ?? []);
    } catch {
      setStates([]);
    }
  };
  const change = (next: boolean) => {
    setOpen(next);
    if (next) void load();
  };
  const apply = (view: ViewId) => {
    setOpen(false);
    void onApply(visibilityPlan(layers, (layer) => viewShows(view, layer.name)));
  };
  const restore = (state: string) => {
    setOpen(false);
    void onCommand("layerstate.restore", { name: state });
  };
  const remove = async (state: string) => {
    if (await onCommand("layerstate.delete", { name: state })) await load();
  };
  const save = async (event: FormEvent) => {
    event.preventDefault();
    const wanted = name.trim();
    if (wanted === "") return;
    if (await onCommand("layerstate.save", { name: wanted })) {
      setName("");
      await load();
    }
  };
  const heading = "px-2 pt-1 pb-0.5 text-xs font-semibold text-text-dim";
  const item =
    "flex w-full min-w-0 items-baseline gap-2 rounded-sm px-2 py-1 text-start hover:bg-control-hover pointer-coarse:py-2";

  return (
    <Popover
      title={t("Saved views")}
      description={t("Ready-made views and the layer states saved in the drawing.")}
      closeLabel={t("Close")}
      side="bottom"
      open={open}
      onOpenChange={change}
      className="w-72 max-w-[calc(100vw-16px)] p-1"
      trigger={
        <button
          type="button"
          className="inline-flex h-(--bc-control-height) items-center gap-1 rounded-bc px-2 text-xs hover:bg-control-hover"
        >
          <Icon name="named-views" size={14} />
          {t("Views")}
          <Icon name="chevron-down" size={12} />
        </button>
      }
    >
      <div className="flex flex-col text-ui text-text">
        <h3 className={heading}>{t("Ready-made")}</h3>
        <ul>
          {onInvert === undefined ? null : (
            <li>
              <button
                type="button"
                className={item}
                onClick={() => {
                  setOpen(false);
                  onInvert();
                }}
              >
                <span className="shrink-0">{t("Invert")}</span>
                <span className="min-w-0 truncate text-xs text-text-dim">
                  {t("Swap what is shown and hidden")}
                </span>
              </button>
            </li>
          )}
          {availableViews(layers).map((view) => (
            <li key={view}>
              <button type="button" className={item} onClick={() => apply(view)}>
                <span className="shrink-0">{words[view][0]}</span>
                <span className="min-w-0 truncate text-xs text-text-dim">{words[view][1]}</span>
              </button>
            </li>
          ))}
        </ul>
        <h3 className={cx(heading, "mt-1 border-t border-panel-border pt-2")}>
          {t("Saved in this drawing")}
        </h3>
        {states === null ? null : states.length === 0 ? (
          <p className="px-2 py-1 text-xs text-text-dim">{t("No saved views yet.")}</p>
        ) : (
          <ul className="max-h-40 overflow-y-auto">
            {states.map((state) => (
              <li key={state} className="flex items-center gap-1">
                <button type="button" className={item} onClick={() => restore(state)}>
                  <span className="truncate">{state}</span>
                </button>
                <IconButton
                  icon="erase"
                  label={t("Delete view {name}", { name: state })}
                  onClick={() => void remove(state)}
                />
              </li>
            ))}
          </ul>
        )}
        <form className="flex gap-1 px-1 pt-1" onSubmit={(event) => void save(event)}>
          <Input
            aria-label={t("Name of the view to save")}
            placeholder={t("Name")}
            value={name}
            maxLength={255}
            spellCheck={false}
            onChange={(event) => setName(event.target.value)}
            className="min-w-0 flex-1"
          />
          <Button type="submit" disabled={name.trim() === ""}>
            {t("Save current")}
          </Button>
        </form>
      </div>
    </Popover>
  );
}
