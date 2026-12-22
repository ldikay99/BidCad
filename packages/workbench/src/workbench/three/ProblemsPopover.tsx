import { useEngineSession, useEngineState } from "../../engine/index.ts";
import { useI18n } from "../../i18n/index.ts";
import { ToolPopover } from "./ToolPopover.tsx";

/** What the engine could not draw, or drew with a guess; choosing one selects the object and shows it. */
export function ProblemsPopover() {
  const { t, tp, locale } = useI18n();
  const session = useEngineSession();
  const problems = useEngineState((s) => s.view3d?.problems);
  const count = useEngineState((s) => s.view3d?.problemCount ?? 0);
  if (count === 0 || problems === undefined) return null;
  const show = async (handle: string) => {
    await session.call("selection.set", { handles: [handle] }).catch(() => undefined);
    await session.executeCommand("view3d.fit", { handles: [handle] });
  };
  return (
    <ToolPopover
      icon="problems"
      label={tp("{n} problem in the 3D model|{n} problems in the 3D model", count)}
      badge={count}
      wide
    >
      {(close) => (
        <>
          <ul className="flex max-h-64 flex-col gap-1 overflow-auto">
            {problems.map((p) => (
              <li key={`${p.handle}${p.message}`}>
                <button
                  type="button"
                  className="w-full cursor-default rounded-bc px-2 py-1 text-start text-ui hover:bg-control-hover"
                  onClick={() => {
                    close();
                    void show(p.handle);
                  }}
                >
                  {p.message}
                </button>
              </li>
            ))}
          </ul>
          {count > problems.length ? (
            <p className="mt-1 text-xs text-text-dim">
              {t("{n} more not listed.", {
                n: new Intl.NumberFormat(locale).format(count - problems.length),
              })}
            </p>
          ) : null}
        </>
      )}
    </ToolPopover>
  );
}
