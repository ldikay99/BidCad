import { Button, Icon, IconButton } from "@bidcad/ui-kit";
import { useStore } from "zustand";
import { useEngineSession } from "../../../engine/index.ts";
import { useI18n } from "../../../i18n/index.ts";
import { useFocusTarget } from "../../shell/regions.ts";
import { timelineOf } from "./control.ts";
import { filmWords } from "./names.ts";
import { useTimelineRegion } from "./region.ts";
import { Searching } from "./Searching.tsx";

/** There is no animation yet: what to do, and the two buttons that do it. */
export function EmptyTimeline({ loading }: { loading: boolean }) {
  const { t } = useI18n();
  const session = useEngineSession();
  const control = timelineOf(session);
  const region = useTimelineRegion();
  const closer = useFocusTarget("close:timeline");
  const busy = useStore(control.store, (s) => s.busy);
  const error = useStore(control.store, (s) => s.error);
  return (
    <div className="relative flex min-h-0 flex-1 flex-col items-center justify-center gap-3 overflow-auto px-10 py-2 text-center">
      <div className="absolute end-1 top-1">
        <IconButton ref={closer} icon="close" label={t("Close the timeline")} onClick={region.close} />
      </div>
      {loading ? (
        <p role="status" className="text-text-dim">
          {t("Loading…")}
        </p>
      ) : (
        <>
          <p className="max-w-md text-ui text-balance">
            {t(
              "Place the 3D view where your video begins and add the first key, or let BidCad film the house for you.",
            )}
          </p>
          <div className="flex flex-wrap justify-center gap-2">
            <Button variant="primary" disabled={busy} onClick={() => void control.addKey()}>
              <Icon name="key-add" size={16} />
              {t("Add the first key")}
            </Button>
            <Button disabled={busy} onClick={() => void control.begin("model3d.tour.film", filmWords(t))}>
              <Icon name="film" size={16} />
              {t("Make a film of the house")}
            </Button>
          </div>
          <Searching any />
          {error === null ? null : (
            <p role="alert" className="text-xs text-danger">
              {error}
            </p>
          )}
        </>
      )}
    </div>
  );
}
