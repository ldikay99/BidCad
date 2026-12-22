import { Button, Field, Select } from "@bidcad/ui-kit";
import { useState } from "react";
import { useEngineSession } from "../../../engine/index.ts";
import { useI18n } from "../../../i18n/index.ts";
import { show3d } from "../../three/actions.ts";
import { shownSplit } from "../../three/split.ts";
import { DialogFrame } from "../common/DialogFrame.tsx";
import { useEngineLoad } from "../common/useEngineLoad.ts";
import {
  csvOf,
  loadSchedule,
  SCHEDULE_KINDS,
  type Schedule,
  type ScheduleKind,
  totalsOf,
} from "./schedule.ts";

function Table({ schedule, title }: { schedule: Schedule; title: string }) {
  const { t, locale } = useI18n();
  const number = new Intl.NumberFormat(locale, { maximumFractionDigits: 3 });
  const totals = totalsOf(schedule);
  const shown = (v: string | number) => (typeof v === "number" ? number.format(v) : v);
  if (schedule.rows.length === 0) {
    return (
      <p role="status" className="text-text-dim">
        {t("There is nothing to list yet.")}
      </p>
    );
  }
  return (
    <table className="w-full border-collapse text-ui">
      <caption className="sr-only">{title}</caption>
      <thead className="sticky top-0 bg-panel text-xs text-text-dim">
        <tr>
          {schedule.columns.map((c) => (
            <th key={c} scope="col" className="border-b border-panel-border p-1 text-start font-semibold">
              {c}
            </th>
          ))}
        </tr>
      </thead>
      <tbody>
        {schedule.rows.map((row, i) => (
          // biome-ignore lint/suspicious/noArrayIndexKey: rows of a report have no identity.
          <tr key={i} className="border-b border-panel-border/50">
            {row.map((v, k) => (
              <td key={schedule.columns[k]} className="p-1 align-top">
                {shown(v)}
              </td>
            ))}
          </tr>
        ))}
      </tbody>
      {totals === null ? null : (
        <tfoot className="font-semibold">
          <tr>
            {totals.map((v, k) => (
              <td key={schedule.columns[k]} className="border-t border-panel-border p-1">
                {v === null ? (k === 0 ? t("Total") : "") : number.format(v)}
              </td>
            ))}
          </tr>
        </tfoot>
      )}
    </table>
  );
}

/** Doors, windows, rooms, furniture, materials and services as tables. */
export function SchedulesDialog({ onClose }: { onClose: () => void }) {
  const { t } = useI18n();
  const session = useEngineSession();
  const [kind, setKind] = useState<ScheduleKind>("doors");
  const { state } = useEngineLoad(loadSchedule, kind);
  const [copied, setCopied] = useState(false);
  const names: Record<ScheduleKind, string> = {
    doors: t("Doors"),
    windows: t("Windows"),
    rooms: t("Rooms"),
    furniture: t("Furniture"),
    materials: t("Materials"),
    services: t("Services"),
  };
  const schedule = state.status === "ready" ? state.data : null;
  const empty = schedule === null || schedule.rows.length === 0;

  const insert = async () => {
    onClose();
    // The table goes on the drawing: the person clicks where.
    if (shownSplit(session.store.getState()) === null) await show3d(session, false);
    await session.startCommand("model3d.schedule");
    await session.submit(kind);
  };
  const copy = async () => {
    if (schedule === null) return;
    await navigator.clipboard.writeText(csvOf(schedule));
    setCopied(true);
  };

  return (
    <DialogFrame
      title={t("Schedules")}
      description={t("Lists of what the model holds, with totals.")}
      size="lg"
      onClose={onClose}
      onApply={async () => undefined}
      closeOnly
      extraButtons={
        <>
          <Button disabled={empty} onClick={() => void copy()}>
            {copied ? t("Copied.") : t("Copy as CSV")}
          </Button>
          <Button disabled={empty} onClick={() => void insert()}>
            {t("Insert into the drawing")}
          </Button>
        </>
      }
    >
      <Field label={t("List")}>
        <Select
          aria-label={t("List")}
          value={kind}
          onValueChange={(v) => {
            setKind(v as ScheduleKind);
            setCopied(false);
          }}
          options={SCHEDULE_KINDS.map((k) => ({ value: k, label: names[k] }))}
        />
      </Field>
      <div className="min-h-0 flex-1 overflow-auto">
        {state.status === "error" ? (
          <p role="alert" className="text-danger">
            {state.message}
          </p>
        ) : schedule === null ? (
          <p role="status" className="text-text-dim">
            {t("Loading…")}
          </p>
        ) : (
          <Table schedule={schedule} title={names[kind]} />
        )}
      </div>
    </DialogFrame>
  );
}
