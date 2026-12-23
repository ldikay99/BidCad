import { Button, Field, Input, Select } from "@bidcad/ui-kit";
import { useId, useState } from "react";
import { useI18n } from "../../../i18n/index.ts";

/** Where a new storey goes: over the highest or under the lowest one. */
export type Where = "above" | "below";

/** A new storey: its name, on which side of the building, and with or without a plan. */
export function AddStorey({
  busy,
  onAdd,
}: {
  busy: boolean;
  onAdd: (storey: { name: string; where: Where; choosePlan: boolean }) => void;
}) {
  const { t } = useI18n();
  const id = useId();
  const [open, setOpen] = useState(false);
  const [name, setName] = useState("");
  const [where, setWhere] = useState<Where>("above");
  if (!open) {
    return (
      <Button className="self-start" disabled={busy} onClick={() => setOpen(true)}>
        {t("Add storey…")}
      </Button>
    );
  }
  const add = (choosePlan: boolean) => {
    onAdd({ name: name.trim(), where, choosePlan });
    setOpen(false);
    setName("");
  };
  return (
    <section
      aria-label={t("New storey")}
      className="flex flex-col gap-1 rounded-bc border border-panel-border p-2"
    >
      <Field label={t("Name")} htmlFor={id}>
        <Input
          id={id}
          autoFocus
          className="w-full min-w-0"
          placeholder={t("Automatic")}
          value={name}
          onChange={(e) => setName(e.target.value)}
        />
      </Field>
      <Field label={t("Where")}>
        <Select
          aria-label={t("Where")}
          value={where}
          onValueChange={(v) => setWhere(v === "below" ? "below" : "above")}
          options={[
            { value: "above", label: t("Above the top storey") },
            { value: "below", label: t("Under the lowest storey") },
          ]}
        />
      </Field>
      <div className="flex flex-wrap justify-end gap-1">
        <Button variant="primary" disabled={busy} onClick={() => add(true)}>
          {t("Choose its plan…")}
        </Button>
        <Button disabled={busy} onClick={() => add(false)}>
          {t("Add without a plan")}
        </Button>
        <Button onClick={() => setOpen(false)}>{t("Cancel")}</Button>
      </div>
    </section>
  );
}
