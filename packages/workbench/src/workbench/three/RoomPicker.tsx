import type { Room3d } from "@bidcad/protocol";
import { Select } from "@bidcad/ui-kit";
import { useEffect, useState } from "react";
import { useEngineSession } from "../../engine/index.ts";
import { useI18n } from "../../i18n/index.ts";
import { view3dRequest } from "./actions.ts";

/** No room chosen yet (no handle is a dash). */
const NOWHERE = "-";

/** The rooms of the model, to jump to while walking. Nothing for a model without rooms. */
export function RoomPicker() {
  const { t } = useI18n();
  const session = useEngineSession();
  const [rooms, setRooms] = useState<readonly Room3d[]>([]);
  const [at, setAt] = useState(NOWHERE);
  useEffect(() => {
    let live = true;
    session.engine
      ?.ext("view3d.rooms")
      .then((reply) => {
        if (live) setRooms(reply.value.rooms);
      })
      // Without the list one can still walk.
      .catch(() => undefined);
    return () => {
      live = false;
    };
  }, [session]);
  if (rooms.length === 0) return null;
  const list = rooms.map((room, i) => ({
    value: room.handle,
    label: t("{room} ({area} m²)", {
      room: room.name === "" ? t("Room {n}", { n: i + 1 }) : room.name,
      area: room.area.toFixed(1),
    }),
  }));
  return (
    <div className="mt-2">
      <Select
        aria-label={t("Go to a room")}
        value={at}
        options={[{ value: NOWHERE, label: t("Go to a room…"), disabled: true }, ...list]}
        onValueChange={(handle: string) => {
          setAt(handle);
          void view3dRequest(session, "view3d.walk", { on: true, room: handle });
        }}
      />
    </div>
  );
}
