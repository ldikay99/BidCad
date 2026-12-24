import type { JsonValue } from "@bidcad/engine-client";
import { asArray, asObject, num, str } from "../../dialogs/common/json.ts";

/*
 * What the engine answers about the storeys of a building (`model3d.storeys*`) and about what is wrong
 * with it (`model3d.check*`). The interface never works any of this out: it reads it and asks for
 * changes with commands. Floors and heights are in metres (the unit of the answers that are asked for
 * without one); points and areas are in drawing units.
 */

/** A text of the engine as a code and its parameters, translated by the interface. */
export interface Coded {
  code: string;
  params: Readonly<Record<string, JsonValue>>;
}

/** Who says a value. */
export type By = "plan" | "accepted" | "decided";

export interface Stated {
  by: By;
  /** How sure the engine is of what it read, 0 to 1. */
  sure: number;
  why: string;
  reasons: readonly Coded[];
}

export const VALUES = [
  "name",
  "used",
  "order",
  "floor",
  "height",
  "repeat",
  "area",
  "align",
  "parts",
] as const;
export type ValueName = (typeof VALUES)[number];

export type Point = readonly [number, number];
export type Area = readonly [Point, Point];

export interface Storey {
  id: number;
  name: string;
  used: boolean;
  /** 0 is the ground floor, negative numbers are under it. */
  order: number;
  floor: number;
  /** From floor to floor. */
  height: number;
  repeat: number;
  area: Area | null;
  aligned: boolean;
  /** The levels of the model this storey makes. */
  levels: readonly string[];
  stated: Readonly<Partial<Record<ValueName, Stated>>>;
}

export interface Option extends Coded {
  text: string;
  proposed: boolean;
}

export type About = "used" | "order" | "repeat" | "height" | "align";

export interface Question extends Coded {
  id: string;
  about: About;
  storey: number | null;
  name: string;
  text: string;
  why: string;
  reasons: readonly Coded[];
  sure: number;
  area: Area | null;
  options: readonly Option[];
}

export interface Storeys {
  storeys: readonly Storey[];
  questions: readonly Question[];
  notes: readonly string[];
}

export interface Command {
  id: string;
  params: JsonValue;
}

export interface Finding extends Coded {
  id: string;
  kind: string;
  severity: "error" | "warning";
  message: string;
  suggestion: string;
  storey: number | null;
  level: string;
  at: readonly [number, number, number] | null;
  /** Objects of the 3D model. */
  handles: readonly string[];
  /** Objects of the plan. */
  sources: readonly string[];
  command: Command | null;
  /** For what only a person can say: the command that takes the answer as `is`, and likely answers. */
  answers: (Command & { is: readonly string[] }) | null;
  /** Why it was dismissed. */
  reason: string;
}

export interface Check {
  findings: readonly Finding[];
  /** Findings that are not listed. */
  more: number;
  errors: number;
  dismissed: readonly Finding[];
}

export const NO_CHECK: Check = { findings: [], more: 0, errors: 0, dismissed: [] };

function coded(value: JsonValue | undefined): Coded {
  const o = asObject(value);
  return { code: str(o.code), params: asObject(o.params) };
}

function point(value: JsonValue | undefined): Point | null {
  const a = asArray(value);
  return typeof a[0] === "number" && typeof a[1] === "number" ? [a[0], a[1]] : null;
}

function area(value: JsonValue | undefined): Area | null {
  const [a, b] = asArray(value);
  const low = point(a);
  const high = point(b);
  return low === null || high === null ? null : [low, high];
}

const strings = (value: JsonValue | undefined) =>
  asArray(value).filter((v): v is string => typeof v === "string");

function stated(value: JsonValue | undefined): Stated {
  const o = asObject(value);
  return {
    by: o.by === "decided" || o.by === "accepted" ? o.by : "plan",
    sure: num(o.sure, 1),
    why: str(o.why),
    reasons: asArray(o.reasons).map(coded),
  };
}

function storey(value: JsonValue): Storey {
  const o = asObject(value);
  const said = asObject(o.stated);
  return {
    id: num(o.id, 0),
    name: str(o.name),
    used: o.used === true,
    order: num(o.order, 0),
    floor: num(o.floor, 0),
    height: num(o.height, 0),
    repeat: num(o.repeat, 1),
    area: area(o.area),
    aligned: o.align !== null && o.align !== undefined,
    levels: strings(o.levels),
    stated: Object.fromEntries(VALUES.filter((v) => said[v] !== undefined).map((v) => [v, stated(said[v])])),
  };
}

function option(value: JsonValue): Option {
  const o = asObject(value);
  return { ...coded(value), text: str(o.text), proposed: o.proposed === true };
}

function question(value: JsonValue): Question {
  const o = asObject(value);
  const about = str(o.about);
  return {
    ...coded(value),
    id: str(o.id),
    about:
      about === "used" || about === "order" || about === "repeat" || about === "align" ? about : "height",
    storey: typeof o.storey === "number" ? o.storey : null,
    name: str(o.name),
    text: str(o.text),
    why: str(o.why),
    reasons: asArray(o.reasons).map(coded),
    sure: num(o.sure, 0),
    area: area(o.area),
    options: asArray(o.options).map(option),
  };
}

export function questionsOf(value: JsonValue | undefined): readonly Question[] {
  return asArray(asObject(value).questions).map(question);
}

export function storeysOf(value: JsonValue | undefined): Storeys {
  const o = asObject(value);
  return {
    storeys: asArray(o.storeys).map(storey),
    questions: questionsOf(value),
    notes: strings(o.notes),
  };
}

function finding(value: JsonValue): Finding {
  const o = asObject(value);
  const at = asArray(o.at);
  const command = asObject(o.command);
  const answers = asObject(o.answers);
  return {
    ...coded(value),
    id: str(o.id),
    kind: str(o.kind),
    severity: o.severity === "warning" ? "warning" : "error",
    message: str(o.message),
    suggestion: str(o.suggestion),
    storey: typeof o.storey === "number" ? o.storey : null,
    level: str(o.level),
    at:
      at.length === 3 && at.every((v) => typeof v === "number")
        ? [num(at[0], 0), num(at[1], 0), num(at[2], 0)]
        : null,
    handles: strings(o.handles),
    sources: strings(o.sources),
    command: typeof command.id === "string" ? { id: command.id, params: command.params ?? {} } : null,
    answers:
      typeof answers.id === "string"
        ? { id: answers.id, params: answers.params ?? {}, is: strings(answers.is) }
        : null,
    reason: str(o.reason),
  };
}

/** The answer of `model3d.check`, and the findings that a build carries along. */
export function checkOf(value: JsonValue | undefined): Check {
  const o = asObject(value);
  const findings = asArray(o.findings).map(finding);
  return {
    findings,
    more: num(o.findingsMore, 0),
    errors: num(o.errors, findings.filter((f) => f.severity === "error").length),
    dismissed: asArray(o.dismissed).map(finding),
  };
}

/** Whether an answer has findings (a preview of the model has none). */
export function hasFindings(value: JsonValue | undefined): boolean {
  return Array.isArray(asObject(value).findings);
}

/** The storeys of the model from the top down, as one looks at a section of the building. */
export function fromTop(storeys: readonly Storey[]): readonly Storey[] {
  return storeys.filter((s) => s.used).sort((a, b) => b.order - a.order);
}
