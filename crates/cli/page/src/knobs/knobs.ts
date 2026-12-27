// What a step can be given besides its data (`crates/engine/src/knobs.rs`), such as the parameters
// of its function, and what an arrow makes of a number. Knows nothing of the page.

export type Knob = {
  /** As the code or the command line calls it. */
  name: string;
  takes: "whole" | "number" | "switch" | "text" | "one_of";
  options: string[] | null;
  /** What the step gets now. Nothing if only the code knows it. */
  value: string | null;
  /** The same if the project file says nothing about it. */
  usual: string | null;
  is_set: boolean;
  can_go_back: boolean;
  /** Whether only the project file names it, and not the code. */
  is_extra: boolean;
};

/** Gives a step another value for one of them, or without one, what its code says. */
export type Turn = (step: string, name: string, value: string | null) => void;

/** So many a card shows. The Setup tab has all of them. */
const MOST = 10;

/** What a card shows, and how many more there are. */
export function shownOf(knobs: readonly Knob[]): { shown: readonly Knob[]; more: number } {
  const shown = knobs.slice(0, MOST);
  return { shown, more: knobs.length - shown.length };
}

/** Whether somebody chose this value, and it is not just what the code says. */
export const isChanged = ({ is_set }: Knob): boolean => is_set;

/** Whether two texts are the same value. `7` and `7.0` are. */
export function isSame({ takes }: Pick<Knob, "takes">, one: string | null, other: string | null): boolean {
  if (one === other) return true;
  if (one === null || other === null || (takes !== "whole" && takes !== "number")) return false;
  return one.trim() !== "" && other.trim() !== "" && Number(one) === Number(other);
}

/** With another value, as it will be once the project file has it. */
export function withValue(knob: Knob, value: string | null): Knob {
  const isUsual = knob.can_go_back && (value === null || isSame(knob, value, knob.usual));
  return { ...knob, value: isUsual ? knob.usual : value, is_set: !isUsual };
}

/** Such as 2 for `0.25`. */
function decimalsOf(text: string): number {
  const [, digits = "", power = "0"] = /^[-+]?\d*(?:\.(\d*))?(?:e([-+]?\d+))?$/i.exec(text.trim()) ?? [];
  // A whole number stays one if somebody wrote a point behind it.
  return Math.min(15, Math.max(0, digits.replace(/0+$/, "").length - Number(power)));
}

/** The next value up or down. It goes by the last digit of what the code says: from 0.25 by 0.01,
 * and from 7 by 1. */
export function stepped(knob: Knob, steps: number): string {
  const now = (knob.value ?? "").trim() || "0";
  if (knob.takes === "whole" && /^[-+]?\d+$/.test(now)) return String(BigInt(now) + BigInt(steps));
  const by = decimalsOf(knob.usual ?? now);
  const number = Number(now);
  if (!Number.isFinite(number)) return now;
  const next = (number + steps * 10 ** -by).toFixed(Math.max(by, decimalsOf(now)));
  // There is no zero with a minus for people.
  return /^-0(\.0*)?$/.test(next) ? next.slice(1) : next;
}

/** What a line says under the pointer. */
export function hintOf(knob: Knob): string {
  const { name, usual, is_set, takes } = knob;
  if (!is_set) return `${name}: as the code says`;
  if (usual === null) return name;
  const says = takes === "switch" ? wordOf(usual) : usual === "" ? "an empty text" : usual;
  return `${name}: the code says ${says}`;
}

export const wordOf = (value: string | null): string => (value === "true" ? "on" : "off");

/** What stands there while only the code knows the value. */
export const NO_VALUE = "not set";
