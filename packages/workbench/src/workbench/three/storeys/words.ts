import type { JsonValue } from "@bidcad/engine-client";
import type { I18n } from "@bidcad/i18n";
import { asArray, asObject, num, str } from "../../dialogs/common/json.ts";
import type { Coded, Finding, Option, Question } from "./data.ts";
import type { Lengths } from "./lengths.ts";

/*
 * The words of the engine's codes, in the language of the interface. Every text the engine gives comes
 * with a code and its parameters (lengths in metres, areas in square metres); a code that is not known
 * here keeps the engine's own English text. Names of storeys, rooms and objects are the drawing's.
 */

type Params = Coded["params"];

export interface Words {
  /** Why a value is what it is, one line per reason; the engine's text when a code is unknown. */
  reasons: (reasons: readonly Coded[], fallback: string) => readonly string[];
  question: (q: Question) => string;
  option: (o: Option) => string;
  finding: (f: Finding) => { message: string; suggestion: string };
  /** What an update of the model left to look at. */
  conflict: (c: Coded & { message: string; suggestion: string }) => { message: string; suggestion: string };
}

export function wordsFor({ t, tp }: Pick<I18n, "t" | "tp">, len: Lengths): Words {
  const s = (p: Params, k: string) => str(p[k]);
  const n = (p: Params, k: string) => num(p[k], 0);
  const length = (p: Params, k: string) => len.length(n(p, k));
  const level = (p: Params, k: string) => len.level(n(p, k));
  const names = (value: JsonValue | undefined) =>
    asArray(value)
      .filter((v): v is string => typeof v === "string")
      .join(", ");

  const corner = (which: string): string | null => {
    switch (which) {
      case "lower left":
        return t("With the lower left corners over each other");
      case "lower right":
        return t("With the lower right corners over each other");
      case "upper left":
        return t("With the upper left corners over each other");
      case "upper right":
        return t("With the upper right corners over each other");
      default:
        return null;
    }
  };

  /** What to do about a door that is in the way. */
  const hung = (way: string): string => {
    switch (way) {
      case "other-side":
        return t("Let it open to the other side.");
      case "other-hand":
        return t("Hang it on the other side of the opening.");
      case "both":
        return t("Hang it on the other side of the opening and let it open to the other side.");
      case "sliding":
        return t("Take a sliding door.");
      default:
        return t("Move the door or what is in its way.");
    }
  };
  /** A door as people call it, or another thing by its name. */
  const called = (p: Params, name: "name" | "other"): string => {
    const [thing, mark] =
      name === "name" ? [s(p, "thing"), s(p, "mark")] : [s(p, "otherThing"), s(p, "otherMark")];
    const word =
      thing === "door" ? t("Door") : thing === "window" ? t("Window") : thing === "gate" ? t("Gate") : null;
    if (word === null) return s(p, name);
    return mark === "" ? word : `${word} ${mark}`;
  };
  const free = (p: Params) => ({ wide: length(p, "wide"), high: length(p, "high"), sill: length(p, "sill") });

  const reason = ({ code, params: p }: Coded): string | null => {
    switch (code) {
      case "answered":
        return t("It was answered");
      case "set":
        return t("It was set");
      case "removed":
        return t("It was removed");
      case "area-walls":
        return tp("{n} wall that belongs together|{n} walls that belong together", n(p, "count"));
      case "used-no-floor-plan":
        return t("Its title is “{title}”: that is no floor plan", { title: s(p, "title") });
      case "used-twin":
        return t("The plan “{title}” is of the same storey", { title: s(p, "title") });
      case "used-title":
        return t("Its title is “{title}”", { title: s(p, "title") });
      case "used-asked":
        return t("It is one of the plans that were asked for");
      case "used-not-asked":
        return t("It is not one of the plans that were asked for");
      case "used-chosen-before":
        return t("The plans to use were chosen before it was drawn");
      case "used-crowded":
        return t("It lies in the area of another storey");
      case "same-size":
        return t("They have the same size");
      case "used-walls":
        return t("It has walls and rooms like a floor plan");
      case "used-outside":
        return t("It is outside of what the model is made from");
      case "order-twice":
        return tp(
          "{n} plan has a title of the same storey|{n} plans have a title of the same storey",
          n(p, "count"),
        );
      case "order-level":
        return t("The level {level} is written on it", { level: level(p, "level") });
      case "order-stairs":
        return p.direction === "up" ? t("Its stairs only go up") : t("Its stairs only go down");
      case "order-sheet":
        return t("Its title names no storey, and it is number {number} of {count} on the sheet", {
          number: n(p, "number"),
          count: n(p, "count"),
        });
      case "but-level":
        return s(p, "name") === ""
          ? t("But its level {level} is not over the {below} of the storey below", {
              level: level(p, "level"),
              below: level(p, "below"),
            })
          : t("But its level {level} is not over the {below} of “{name}”", {
              level: level(p, "level"),
              below: level(p, "below"),
              name: s(p, "name"),
            });
      case "order-among":
        return t("Its title and its level say where it goes");
      case "order-unknown":
        return t("Nothing says where it goes, so it is the highest");
      case "order-only":
        return t("It is the only floor plan");
      case "order-title":
        return t("Its title says it");
      case "order-typical":
        return t("It is called typical: it stands over the storeys with a title of their own");
      case "order-asked":
        return t("The plans were asked for in this order");
      case "name-title":
        return t("Its title");
      case "name-no-title":
        return t("It has no title");
      case "repeat-title":
        return t("Its title names the storeys {from} to {to}", { from: n(p, "from"), to: n(p, "to") });
      case "repeat-levels":
        return tp(
          "The levels of {n} storey, {height} apart, are written on it|The levels of {n} storeys, {height} apart, are written on it",
          n(p, "count"),
          { height: length(p, "height") },
        );
      case "repeat-gap":
        return tp(
          "The titles leave {n} storey between it and the next plan|The titles leave {n} storeys between it and the next plan",
          n(p, "count"),
        );
      case "repeat-typical-titles":
        return t("It is called typical, and the titles leave these storeys for it");
      case "repeat-typical-levels":
        return t("It is called typical, and the levels of the next plan leave these storeys for it");
      case "repeat-typical":
        return t("It is called typical: how many is not written");
      case "repeat-one":
        return t("One plan, one storey");
      case "align-axes":
        return t("The axes {names} of both plans lie over each other", { names: names(p.names) });
      case "align-walls":
        return t("{percent} % of its walls stand over walls of the storey below", {
          percent: n(p, "percent"),
        });
      case "align-few-walls":
        return t("Only {percent} % of its walls stand over walls of the storey below", {
          percent: n(p, "percent"),
        });
      case "but-also":
        return t("But it would stand as well {distance} away", { distance: length(p, "distance") });
      case "align-lowest":
        return t("It is the lowest storey");
      case "align-outline":
        return t("Both plans have the same outline");
      case "and-stairs":
        return t("The stairs of both are in the same place");
      case "align-matched":
        return t("The plans were matched");
      case "height-levels":
        return t("The levels written on its plan are {height} apart", { height: length(p, "height") });
      case "height-between": {
        const lowIn = p.lowIn;
        const values = { low: level(p, "low"), high: level(p, "high"), highIn: s(p, "highIn") };
        return typeof lowIn === "string"
          ? t("{low} is written in “{lowIn}” and {high} in “{highIn}”", { ...values, lowIn })
          : t("{low} is written in its rooms and {high} in “{highIn}”", values);
      }
      case "height-like":
        return t("As “{name}”: its own plan does not say it", { name: s(p, "name") });
      case "height-floors":
        return t("The floors of “{name}” and “{next}” are set", { name: s(p, "name"), next: s(p, "next") });
      case "height-floor":
        return t("The floor of “{name}” is set", { name: s(p, "name") });
      case "height-asked":
        return t("The height that was asked for");
      case "unusual":
        return t("That is unusual for one storey");
      case "height-impossible":
        return t("The levels on the plans leave no height a storey can have");
      case "height-usual":
        return t("A usual height: the plans do not say it");
      case "floor-rooms":
        return t("{level} is written in {count} of its rooms", {
          level: level(p, "level"),
          count: n(p, "count"),
        });
      case "floor-ground-level":
        return t("The heights of the model count from the ground floor; {level} is written on its plan", {
          level: level(p, "level"),
        });
      case "floor-ground":
        return t("The heights of the model count from the ground floor");
      case "floor-over":
        return t("{height} over the floor of “{name}”", { height: length(p, "height"), name: s(p, "name") });
      case "floor-under":
        return t("{height} under the floor of “{name}”", { height: length(p, "height"), name: s(p, "name") });
      case "part-level":
        return t("{level} is written in {rooms}", { level: level(p, "level"), rooms: names(p.rooms) });
      default:
        return null;
    }
  };

  const question = (q: Question): string => {
    const p = q.params;
    switch (q.code) {
      case "storey-used":
        return t("Is the plan “{title}” a storey of its own?", { title: s(p, "title") });
      case "storey-order":
        return t("In which order do the plans stand over each other, from the bottom up?");
      case "storey-repeat":
        return t("How many storeys does the plan of “{name}” stand for?", { name: s(p, "name") });
      case "storey-height":
        return t("How high is “{name}” from floor to floor?", { name: s(p, "name") });
      case "storey-align":
        return t("Where does “{name}” stand over “{below}”?", { name: s(p, "name"), below: s(p, "below") });
      default:
        return q.text;
    }
  };

  const option = (o: Option): string => {
    const p = o.params;
    switch (o.code) {
      case "used-yes":
        return t("Yes: it is one more storey");
      case "used-no":
        return t("No: leave it out");
      case "order":
        return t("From the bottom up: {names}", { names: names(p.names) });
      case "repeat":
        return tp("Only {n} storey|{n} equal storeys", n(p, "times"));
      case "height":
        return length(p, "height");
      case "height-one":
        return t("{height}: it is one high storey", { height: length(p, "height") });
      case "height-two":
        return t("Two storeys of {height} with the same plan", { height: length(p, "height") });
      case "align-proposed":
        return t("As it is proposed");
      case "align-walls":
        return t("With {percent} % of its walls over those below", { percent: n(p, "percent") });
      case "align-corners":
        return corner(s(p, "corner")) ?? o.text;
      default:
        return o.text;
    }
  };

  const ways = (right: number, up: number): string => {
    const list: string[] = [];
    if (Math.abs(right) >= 0.005) {
      const length = len.length(Math.abs(right));
      list.push(right > 0 ? t("{length} to the right", { length }) : t("{length} to the left", { length }));
    }
    if (Math.abs(up) >= 0.005) {
      const length = len.length(Math.abs(up));
      list.push(
        up > 0 ? t("{length} up on the sheet", { length }) : t("{length} down on the sheet", { length }),
      );
    }
    const [first = "", second] = list;
    return second === undefined ? first : t("{first} and {second}", { first, second });
  };

  const message = (f: Finding): string | null => {
    const p = f.params;
    const storey = s(p, "storey");
    const lvl = s(p, "level");
    const name = s(p, "name");
    const to = s(p, "to");
    const count = n(p, "count");
    const column = p.thing === "column";
    switch (f.code) {
      case "outdated":
        return tp(
          "The model is older than the plan and its storeys: {n} object would be different now. The other findings are those of the old model.|The model is older than the plan and its storeys: {n} objects would be different now. The other findings are those of the old model.",
          count,
        );
      case "unsupported-air":
        if (count === 1) {
          return column
            ? t("The column “{name}” of “{level}” has nothing under it: no floor, no wall and no column.", {
                name,
                level: lvl,
              })
            : t("The wall “{name}” of “{level}” has nothing under it: no floor, no wall and no column.", {
                name,
                level: lvl,
              });
        }
        return column
          ? tp(
              "{n} column of “{level}” has nothing under it: no floor, no wall and no column.|{n} columns of “{level}” have nothing under them: no floor, no wall and no column.",
              count,
              { level: lvl },
            )
          : tp(
              "{n} wall of “{level}” has nothing under it: no floor, no wall and no column.|{n} walls of “{level}” have nothing under them: no floor, no wall and no column.",
              count,
              { level: lvl },
            );
      case "unsupported-column":
        return count === 1
          ? t("The column “{name}” of “{level}” stands on a floor without a column or a wall under it.", {
              name,
              level: lvl,
            })
          : tp(
              "{n} column of “{level}” stands on a floor without a column or a wall under it.|{n} columns of “{level}” stand on a floor without a column or a wall under them.",
              count,
              { level: lvl },
            );
      case "unsupported-out": {
        const out = length(p, "out");
        if (count === 1) {
          return column
            ? t(
                "The column “{name}” of “{level}” stands more than {out} out from every wall and column below.",
                {
                  name,
                  level: lvl,
                  out,
                },
              )
            : t(
                "The wall “{name}” of “{level}” stands more than {out} out from every wall and column below.",
                {
                  name,
                  level: lvl,
                  out,
                },
              );
        }
        return column
          ? tp(
              "{n} column of “{level}” stands more than {out} out from every wall and column below.|{n} columns of “{level}” stand more than {out} out from every wall and column below.",
              count,
              { level: lvl, out },
            )
          : tp(
              "{n} wall of “{level}” stands more than {out} out from every wall and column below.|{n} walls of “{level}” stand more than {out} out from every wall and column below.",
              count,
              { level: lvl, out },
            );
      }
      case "misaligned":
        return t(
          "“{storey}” does not line up with the storey below: {now} % of its walls stand over walls, and it would be {best} % if it were {ways}.",
          { storey, now: n(p, "now"), best: n(p, "best"), ways: ways(n(p, "right"), n(p, "up")) },
        );
      case "stair-nowhere":
        return t(
          "The stair of “{level}” leads to no storey: there is none over it, and it runs into the roof.",
          {
            level: lvl,
          },
        );
      case "stair-to-nothing":
        return t("The stair of “{level}” leads to nothing: there is no floor over it.", { level: lvl });
      case "stair-no-floor":
        return t("The stair of “{level}” ends at the height of “{to}”, where there is no floor to step on.", {
          level: lvl,
          to,
        });
      case "stair-short":
        return t("The stair of “{level}” climbs {climbs} and ends {by} below the floor of “{to}”.", {
          level: lvl,
          to,
          climbs: length(p, "climbs"),
          by: length(p, "by"),
        });
      case "stair-long":
        return t("The stair of “{level}” climbs {climbs} and ends {by} above the floor of “{to}”.", {
          level: lvl,
          to,
          climbs: length(p, "climbs"),
          by: length(p, "by"),
        });
      case "stair-opening":
        return t("The stair of “{level}” runs into “{name}”: the floor over it has no opening there.", {
          level: lvl,
          name,
        });
      case "stair-headroom":
        return t(
          "On the stair of “{level}” there is only {room} over a step, under “{name}”; {needed} is needed.",
          {
            level: lvl,
            name,
            room: length(p, "room"),
            needed: length(p, "needed"),
          },
        );
      case "door-blocked":
        return t("“{name}” hits “{other}” when it is opened: it opens only {share} % of its way.", {
          name: called(p, "name"),
          other: called(p, "other"),
          share: n(p, "share"),
        });
      case "door-stair":
        return t("“{name}” opens over the steps of “{other}”: there is no landing to stand on.", {
          name: called(p, "name"),
          other: called(p, "other"),
        });
      case "doors-meet":
        return t("“{name}” and “{other}” hit each other when both are open.", {
          name: called(p, "name"),
          other: called(p, "other"),
        });
      case "door-way":
        return t("When it is open, “{name}” stands before “{other}”.", {
          name: called(p, "name"),
          other: called(p, "other"),
        });
      case "window-escape":
      case "window-escape-small":
        return t(
          "Nobody gets out of “{room}” through a window: “{name}” leaves {wide} × {high} free, {sill} over the floor.",
          { room: s(p, "room"), name: called(p, "name"), ...free(p) },
        );
      case "slab-missing":
        return t(
          "“{level}” has no floor on about {area}, and neither a stair nor a shaft goes through there.",
          {
            level: lvl,
            area: len.area(n(p, "area")),
          },
        );
      case "roof-missing":
        return t("“{level}” has neither a storey nor a roof over it on about {area}.", {
          level: lvl,
          area: len.area(n(p, "area")),
        });
      case "slab-overlap":
        return t("The slabs “{first}” and “{second}” are in each other on about {area}.", {
          first: s(p, "first"),
          second: s(p, "second"),
          area: len.area(n(p, "area")),
        });
      case "roof-overlap":
        return t("The roofs “{first}” and “{second}” are in each other on about {area}.", {
          first: s(p, "first"),
          second: s(p, "second"),
          area: len.area(n(p, "area")),
        });
      case "same-place":
        return t(
          "“{second}” has a face in the same place as “{first}”, on about {area}, and they look different.",
          { first: s(p, "first"), second: s(p, "second"), area: len.area(n(p, "area")) },
        );
      case "same-place-many":
        return t(
          "{count} objects such as “{second}” have a face in the same place as “{first}”, on about {area}, and they look different.",
          {
            count: n(p, "count"),
            first: s(p, "first"),
            second: s(p, "second"),
            area: len.area(n(p, "area")),
          },
        );
      case "level-mark":
        return t("The floor of “{storey}” is at {floor}, and its plan says {mark} in “{room}”.", {
          storey,
          room: s(p, "room"),
          floor: level(p, "floor"),
          mark: level(p, "mark"),
        });
      case "level-mark-repeat":
        return t(
          "Storey {nth} of “{storey}” is at {floor}, and the plan has no such level: it says {marks}.",
          {
            storey,
            nth: n(p, "nth"),
            floor: level(p, "floor"),
            marks: asArray(p.marks)
              .map((v) => len.level(num(v, 0)))
              .join(", "),
          },
        );
      case "level-mark-room":
        return t("The floor of “{room}” in “{storey}” is at {floor}, and the plan says {mark} there.", {
          storey,
          room: s(p, "room"),
          floor: level(p, "floor"),
          mark: level(p, "mark"),
        });
      case "two-plans":
        return t("There are two plans in the area of “{storey}”, and only one of them is in the model.", {
          storey,
        });
      case "two-titles":
        return t(
          "The plan of “{storey}” has a second title, “{title}”: it looks like two plans that were read as one.",
          {
            storey,
            title: s(p, "title"),
          },
        );
      case "no-plan":
        return t("There is no plan for “{storey}”: the model has nothing at {floor}.", {
          storey,
          floor: level(p, "floor"),
        });
      case "opening-above":
        return tp(
          "{n} opening of “{level}” goes up to {top} over the floor in a wall that is only {wall} high.|{n} openings of “{level}” go up to {top} over the floor in a wall that is only {wall} high.",
          count,
          { level: lvl, top: length(p, "top"), wall: length(p, "wall") },
        );
      case "door-low":
        return tp(
          "{n} door of “{level}” is only {height} high.|{n} doors of “{level}” are only {height} high.",
          count,
          { level: lvl, height: length(p, "height") },
        );
      case "shaft-gap":
        return t(
          "The shaft “{name}” of “{level}” does not go on in “{to}”, and it is there again higher up.",
          {
            name,
            level: lvl,
            to,
          },
        );
      case "shaft-ends":
        return t("The shaft “{name}” of “{level}” does not go on in “{to}”.", { name, level: lvl, to });
      case "riser-drain":
        return t("The drain pipe of “{level}” has no pipe under it in “{to}”.", { level: lvl, to });
      case "riser-vent":
        return t("The vent pipe of “{level}” has no pipe over it in “{to}”: it must reach the open air.", {
          level: lvl,
          to,
        });
      case "sign-white":
        return t(
          "The light of “{material}” is so bright that pictures show it white and not in its colour.",
          { material: s(p, "material") },
        );
      case "maybe-wall":
        return t("Two lines {length} long and {thickness} apart may be a wall.", {
          length: length(p, "length"),
          thickness: length(p, "thickness"),
        });
      case "maybe-walls":
        return tp(
          "{n} more pair of lines may be a wall and stays as it is drawn.|{n} more pairs of lines may be walls and stay as they are drawn.",
          count,
        );
      case "unknown-shape":
        return tp(
          "{n} outline of {length} x {width} on the plan could not be named.|{n} outlines of {length} x {width} on the plan could not be named.",
          count,
          { length: length(p, "length"), width: length(p, "width") },
        );
      case "unknown-shapes":
        return tp(
          "{n} more outline of the size of furniture stays as it is drawn.|{n} more outlines of the size of furniture stay as they are drawn.",
          count,
        );
      case "room-area":
        return t("“{name}”: the plan says {written}, and its walls enclose {area}.", {
          name: s(p, "name") === "" ? t("Room") : s(p, "name"),
          written: len.area(n(p, "written")),
          area: len.area(n(p, "area")),
        });
      default:
        return null;
    }
  };

  const suggestion = ({ code, params: p }: Coded): string | null => {
    switch (code) {
      case "outdated":
        return t("Bring the model up to date first.");
      case "unsupported-air":
        return t(
          "Look whether the storey is where it belongs, or give it a wall, a column or a floor below.",
        );
      case "unsupported-column":
        return t(
          "Carry the column down to the foundation, or have the beam or the slab under it calculated.",
        );
      case "unsupported-out":
        return t("Look whether the storey is where it belongs, or add what carries it.");
      case "misaligned":
        return t("Move the storey there, or dismiss this if it is meant to be so.");
      case "stair-nowhere":
        return t(
          "Draw or use the storey over it, or erase the stair. If it leads to a terrace on the roof, cut its opening and dismiss this.",
        );
      case "stair-to-nothing":
        return t("Make the floor it leads to, or erase the stair.");
      case "stair-no-floor":
        return t("Look whether the storeys line up, or turn or move the stair.");
      case "stair-short":
      case "stair-long":
        return t("Make it as high as the floor it leads to, with as many steps as it needs.");
      case "stair-opening":
        return t("Make the model again with the stair on the plan, or cut the opening into the floor.");
      case "stair-headroom":
        return t("Make the opening in the floor longer, or the stair steeper or turned.");
      case "door-blocked":
      case "door-stair":
      case "doors-meet":
      case "door-way":
        return hung(s(p, "way"));
      case "window-escape":
        return t("Take a window with a leaf that opens all the way.");
      case "window-escape-small":
        return t("Make a window larger or its sill lower, with a leaf that opens all the way.");
      case "slab-missing":
        return t(
          "Make the model again from the plan, draw the slab, or dismiss this if the room below is as high as two storeys.",
        );
      case "roof-missing":
        return t(
          "Make the model again from the plan or draw the roof, or dismiss this if it is meant to be open.",
        );
      case "slab-overlap":
      case "roof-overlap":
        return t("Erase one of them, or cut it where the other is.");
      case "same-place":
      case "same-place-many":
        return t("Move one of them out by a few millimetres, or cut one where the other is.");
      case "level-mark":
        return t("Put the storey where the plan says, or dismiss this if the plan is wrong.");
      case "level-mark-repeat":
        return t("Give the storeys the height the levels say, or dismiss this if the plan is wrong.");
      case "level-mark-room":
        return t("Give the room its own floor level, or dismiss this if the plan is wrong.");
      case "two-plans":
        return t(
          "Make the other one a storey of its own, make the area of this one smaller, or erase the plan that is not wanted.",
        );
      case "two-titles":
        return t("Draw the plans further apart, or choose the area of each storey.");
      case "no-plan":
        return t("Choose the area of its plan, let another storey stand for it, or leave it out.");
      case "opening-above":
        return t("Make the openings lower or the storey higher.");
      case "door-low":
        return t("Look at the height of the storey and of the door.");
      case "shaft-gap":
      case "shaft-ends":
        return t("Draw it in the plan of the storey over it too, or dismiss this if it ends there.");
      case "riser-drain":
        return t(
          "Draw where it goes down on the plan of the storey below, or dismiss this if it runs in the floor.",
        );
      case "riser-vent":
        return t(
          "Draw where it goes up on the plan of the storey above, or dismiss this if it leaves through the wall.",
        );
      case "sign-white":
        return t("Make it a steady sign that keeps its colour, or dismiss this if it is a lamp.");
      case "maybe-wall":
        return t("Say that it is a wall, or that it is nothing. Until then it stays lines.");
      case "unknown-shape":
        return t("Say what it is, or that it is nothing. Until then it stays lines.");
      case "maybe-walls":
      case "unknown-shapes":
        return t("Answer the others first: these come next. Or dismiss this if nothing of it matters.");
      case "room-area":
        return t(
          "Look at its walls: one may be missing or too many. Dismiss this if the plan counts the area in another way.",
        );
      default:
        return null;
    }
  };

  const property = (value: JsonValue | undefined): string => {
    const o = asObject(value);
    const key = str(o.property);
    switch (key) {
      case "position":
        return t("position");
      case "height":
        return t("height");
      case "width":
        return t("width");
      case "material":
        return t("material");
      case "layer":
        return t("layer");
      case "thickness":
        return t("thickness");
      default:
        return key;
    }
  };

  const opening = (kind: string): string =>
    kind === "door" ? t("door") : kind === "window" ? t("window") : t("opening");

  const conflict = ({ code, params: p }: Coded, fallback: string): string => {
    const name = s(p, "name");
    switch (code) {
      case "taken-over":
        return t(
          "This model was made before the drawing kept what it comes from. What is in it stays as it is, and follows the plan from here on.",
        );
      case "plan-moved":
        return tp(
          "The whole plan moved and its model moved with it; {n} 3D object added by hand stayed where it was.|The whole plan moved and its model moved with it; {n} 3D objects added by hand stayed where they were.",
          n(p, "count"),
        );
      case "not-as-the-plan":
        return t(
          "{name} is not as the plan says ({properties}); it is not known whether it was changed by hand, so it was left as it is.",
          { name, properties: asArray(p.properties).map(property).join(", ") },
        );
      case "changed-on-both-sides":
        return t(
          "{name}: its {property} was changed by hand and in the plan; what was done by hand was kept.",
          {
            name,
            property: property(p),
          },
        );
      case "locked":
        return t("{name} is on the locked layer “{layer}” and does not follow the plan.", {
          name,
          layer: s(p, "layer"),
        });
      case "could-not-follow":
        return t(
          "{name} could not follow the plan with what was changed by hand, and was left as it is. {reason}",
          {
            name,
            reason: s(p, "reason"),
          },
        );
      case "not-made":
        return t("{name} could not be made: {reason}", { name, reason: s(p, "reason") });
      case "opening-gone":
        return t("{name}: the {opening} changed by hand is gone from the plan and was taken out.", {
          name,
          opening: opening(s(p, "opening")),
        });
      case "opening-added":
        return t(
          "{name}: the plan has a {opening} where one was added by hand; the one added by hand was kept.",
          {
            name,
            opening: opening(s(p, "opening")),
          },
        );
      case "opening-no-room":
        return t("{name}: a {opening} does not fit in it any more and was taken out.", {
          name,
          opening: opening(s(p, "opening")),
        });
      case "opening-too-high":
        return t("{name}: a {opening} is higher than the wall and was taken out.", {
          name,
          opening: opening(s(p, "opening")),
        });
      case "openings-met":
        return p.kept === "hand"
          ? t("{name}: two openings met at the same place; the {opening} added by hand was kept.", {
              name,
              opening: opening(s(p, "opening")),
            })
          : t("{name}: two openings met at the same place; the {opening} that was there was kept.", {
              name,
              opening: opening(s(p, "opening")),
            });
      case "gone-but-locked":
        return t("{name} is gone from the plan but is on a locked layer: it was left.", { name });
      case "gone":
        return t(
          "{name} is gone from the plan, so it was taken out of the model although it was changed by hand.",
          {
            name,
          },
        );
      default:
        return fallback;
    }
  };

  const remedy = (code: string): string | null => {
    switch (code) {
      case "not-as-the-plan":
        return t("Erase it and update with the erased objects restored to get the one of the plan.");
      case "changed-on-both-sides":
        return t("Set it again if the plan is right.");
      case "locked":
      case "gone-but-locked":
        return t("Unlock the layer and update again.");
      case "could-not-follow":
        return t("Correct it by hand, or erase it and update with the erased objects restored.");
      case "gone":
        return t("It comes back with its changes when the plan has it again; undo brings it back now.");
      case "opening-gone":
      case "opening-added":
      case "opening-no-room":
      case "opening-too-high":
      case "openings-met":
        return t("Look at it in the 3D view.");
      default:
        return null;
    }
  };

  return {
    reasons: (reasons, fallback) => {
      const texts = reasons.map(reason);
      const known = texts.filter((x): x is string => x !== null);
      // One reason that is not known would leave half a sentence: the engine's own text says all.
      if (known.length < texts.length || known.length === 0) return fallback === "" ? [] : [fallback];
      return known;
    },
    question,
    option,
    finding: (f) => ({
      message: message(f) ?? f.message,
      suggestion: suggestion(f) ?? f.suggestion,
    }),
    conflict: (c) => ({
      message: conflict(c, c.message),
      suggestion: remedy(c.code) ?? c.suggestion,
    }),
  };
}
