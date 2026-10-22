import type { ColorInfo, JsonValue } from "@bidcad/engine-client";
import { Button, Checkbox, Field, Input, Select, type SelectOption } from "@bidcad/ui-kit";
import { useId, useState } from "react";
import { swatchColor } from "../../palettes/format.ts";
import { useValueText } from "../../palettes/useValueText.ts";
import { asObject, bool, num, str } from "../common/json.ts";
import { NumberInput } from "../common/NumberInput.tsx";
import { SelectColorDialog } from "../pickers/SelectColorDialog.tsx";
import { SelectLineweightDialog } from "../pickers/SelectLineweightDialog.tsx";
import type { DimFields } from "./model.ts";

/** What every field component of the dimension style editor gets: the edited fields and how to change one. */
export interface FieldsProps {
  fields: DimFields;
  set: (field: string, value: JsonValue) => void;
}

export function NumField({
  label,
  field,
  fields,
  set,
  min,
  max,
  integer,
}: FieldsProps & { label: string; field: string; min?: number; max?: number; integer?: boolean }) {
  const id = useId();
  return (
    <Field label={label} htmlFor={id}>
      <NumberInput
        id={id}
        value={num(fields[field], 0)}
        {...(min === undefined ? {} : { min })}
        {...(max === undefined ? {} : { max })}
        {...(integer === undefined ? {} : { integer })}
        onValueChange={(value) => set(field, value)}
      />
    </Field>
  );
}

export function TextField({ label, field, fields, set }: FieldsProps & { label: string; field: string }) {
  const id = useId();
  return (
    <Field label={label} htmlFor={id}>
      <Input id={id} value={str(fields[field])} onChange={(event) => set(field, event.target.value)} />
    </Field>
  );
}

/** A check box that is not tied to a field (one bit of a bit mask, for instance). */
export function Check({
  label,
  checked,
  onChange,
}: {
  label: string;
  checked: boolean;
  onChange: (on: boolean) => void;
}) {
  return (
    <Checkbox checked={checked} onCheckedChange={(value) => onChange(value === true)}>
      {label}
    </Checkbox>
  );
}

export function FlagField({ label, field, fields, set }: FieldsProps & { label: string; field: string }) {
  return <Check label={label} checked={bool(fields[field])} onChange={(on) => set(field, on)} />;
}

/** A list whose choices are whole numbers in the engine (DIMTAD 0 to 3, DIMFIT, …). */
export function ChoiceField({
  label,
  field,
  fields,
  set,
  options,
  fallback = 0,
}: FieldsProps & { label: string; field: string; options: readonly SelectOption[]; fallback?: number }) {
  const id = useId();
  return (
    <Field label={label} htmlFor={id}>
      <Select
        id={id}
        value={String(num(fields[field], fallback))}
        options={options}
        onValueChange={(value) => set(field, Number(value))}
      />
    </Field>
  );
}

/** A list whose choices are names (a text style, an arrowhead). */
export function NameField({
  label,
  field,
  fields,
  set,
  options,
  value,
}: FieldsProps & { label: string; field: string; options: readonly SelectOption[]; value?: string }) {
  const id = useId();
  return (
    <Field label={label} htmlFor={id}>
      <Select
        id={id}
        value={value ?? str(fields[field])}
        options={options}
        onValueChange={(next) => set(field, next)}
      />
    </Field>
  );
}

function colorOf(value: JsonValue | undefined): ColorInfo {
  const o = asObject(value);
  switch (o.kind) {
    case "byLayer":
      return { kind: "byLayer" };
    case "index":
      return { kind: "index", value: num(o.value, 7) };
    case "rgb":
      return { kind: "rgb", value: str(o.value, "#ffffff") };
    default:
      return { kind: "byBlock" };
  }
}

/** A colour: a button showing it that opens Select Color. */
export function ColorField({ label, field, fields, set }: FieldsProps & { label: string; field: string }) {
  const id = useId();
  const words = useValueText();
  const [open, setOpen] = useState(false);
  const color = colorOf(fields[field]);
  const paint = swatchColor(color);
  return (
    <Field label={label} htmlFor={id}>
      <Button id={id} className="w-full justify-start" onClick={() => setOpen(true)}>
        <span
          className="block size-3.5 rounded-sm border border-field-border"
          style={paint === null ? undefined : { backgroundColor: paint }}
        />
        <span className="truncate">{words.color(color)}</span>
      </Button>
      {open ? (
        <SelectColorDialog
          value={color}
          allowByLayer
          allowByBlock
          onSelect={(chosen) => set(field, { ...chosen })}
          onClose={() => setOpen(false)}
        />
      ) : null}
    </Field>
  );
}

/** A lineweight: a button showing it that opens the Lineweight list. */
export function LineweightField({
  label,
  field,
  fields,
  set,
}: FieldsProps & { label: string; field: string }) {
  const id = useId();
  const words = useValueText();
  const [open, setOpen] = useState(false);
  const code = num(fields[field], -2);
  return (
    <Field label={label} htmlFor={id}>
      <Button id={id} className="w-full justify-start" onClick={() => setOpen(true)}>
        <span className="truncate">{words.lineweight(code)}</span>
      </Button>
      {open ? (
        <SelectLineweightDialog
          value={code}
          allowByLayer
          allowByBlock
          onSelect={(chosen) => set(field, chosen)}
          onClose={() => setOpen(false)}
        />
      ) : null}
    </Field>
  );
}
