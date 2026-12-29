// How numbers, days and values are written in a chart, and which numbers stand beside it.

import type { Said, Val } from "./figure.ts";

/** A formatter is slow to make and quick to use, and a chart writes the same way often. */
const makers = new Map<string, Intl.NumberFormat>();

export function write(value: number, options: Intl.NumberFormatOptions): string {
  const key = JSON.stringify(options);
  const known = makers.get(key) ?? new Intl.NumberFormat("en", options);
  makers.set(key, known);
  return known.format(value);
}

/** A number that somebody reads. */
export function numberWords(value: number): string {
  const size = Math.abs(value);
  if (value !== 0 && (size >= 1e15 || size < 1e-6)) return value.toExponential(2);
  return write(value, size < 1 ? { maximumSignificantDigits: 3 } : { maximumFractionDigits: 2 });
}

/** One from left to right can be a year, so it has no commas. */
export function placeWords(value: number): string {
  const size = Math.abs(value);
  // Of a very small one, six digits would leave little or nothing.
  if (size >= 1e15 || size < 1e-4) return numberWords(value);
  return write(value, { useGrouping: false, maximumFractionDigits: 6 });
}

export function percentWords(percent: number): string {
  const digits = percent === 0 || percent === 100 ? 0 : 1;
  // Nobody may read all or nothing where it is only nearly so.
  if (percent > 0 && percent < 0.1) return "under 0.1%";
  if (percent < 100 && percent > 99.9) return "over 99.9%";
  return `${write(percent, { maximumFractionDigits: digits })}%`;
}

/** The same where there is little room. */
export function shortPercentWords(percent: number): string {
  if (percent > 0 && percent < 1) return "<1%";
  return percent < 100 && percent > 99 ? ">99%" : `${Math.round(percent)}%`;
}

export const MONTHS = [
  "January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December",
];

/** `28 November 2026`, and with the time if it is not only about days. The year can be left out
 * where all have the same. With `isFine`, it says parts of a second too. */
export function timeWords(time: number, isDay: boolean, hasYear = true, isFine = false): string {
  // Farther away than a browser can say.
  if (Math.abs(time) > 8.64e15) return placeWords(time);
  const at = new Date(time);
  const day = `${at.getUTCDate()} ${MONTHS[at.getUTCMonth()]}${hasYear ? ` ${at.getUTCFullYear()}` : ""}`;
  if (isDay) return day;
  const clock = at.toISOString().split("T")[1]!;
  // What a browser knows of a time has whole milliseconds, and a sound needs more.
  const part = isFine ? Math.min(999.999, ((time % 1000) + 1000) % 1000).toFixed(3).padStart(7, "0").replace(".", "").replace(/0+$/, "") : "";
  if (part !== "") return `${day}, ${clock.slice(0, 8)}.${part}`;
  return `${day}, ${clock.slice(0, clock.startsWith(":00", 5) ? 5 : 8)}`;
}

export const yearOf = (time: number) => (Math.abs(time) > 8.64e15 ? time : new Date(time).getUTCFullYear());

const sharesOf = ({ count, all }: { count: number; all: number }) => (all === 0 ? "none" : percentWords((count / all) * 100));

type Share = Extract<Val, { count: number }>;
/** A count of rows stays as it is, whatever somebody wants for the values. */
const countOf = ({ count, all, is_amount }: Share, own: (value: number) => string) => [count, all].map(is_amount ? own : numberWords).join(" of ");

/** In a sentence or a cell. `own` is how somebody wants the values to be written. */
export function valueWords(value: Val, own: (value: number) => string = numberWords): string {
  if (typeof value === "string") return value;
  if (typeof value === "number") return own(value);
  if ("rows" in value) return numberWords(value.rows);
  if ("percent" in value) return percentWords(value.percent);
  if ("from" in value) return `${own(value.from)} to ${own(value.to)}`;
  if ("time" in value) return timeWords(value.time, value.is_day, true, true);
  return `${countOf(value, own)} (${sharesOf(value)})`;
}

/** `1 row` and `1,200 rows` */
export const countWords = (count: number, one: string) => `${numberWords(count)} ${one}${count === 1 ? "" : "s"}`;

/** The rows of the box beside the pointer. A percentage always comes with its count. */
export const rowsOf = ({ name, value }: Said, own: (value: number) => string = numberWords): { name: string; words: string }[] =>
  typeof value === "object" && "count" in value
    ? [
        { name, words: countOf(value, own) },
        { name: `Share of ${value.of}`, words: sharesOf(value) },
      ]
    : [{ name, words: valueWords(value, own) }];

/** Three or four round numbers around these two, or as many as `most` allows. */
export function ticksOf(low: number, high: number, most = 3): number[] {
  // Also if only the last digits differ, as with 0.3 and 0.1 + 0.2.
  if (high - low <= Math.max(Math.abs(low), Math.abs(high)) * 1e-10) {
    if (low === 0) return [0, 1];
    [low, high] = low > 0 ? [0, high] : [low, 0];
  }
  const span = high - low;
  if (!Number.isFinite(span) || span < 1e-300) return [low, high];
  for (const unit of unitsOf(span / most)) {
    // Not one more because of the last digit of a fraction.
    const from = Math.floor(low / unit + 1e-9);
    const to = Math.ceil(high / unit - 1e-9);
    if (to - from <= most) return steps(from, to, unit);
  }
  return [low, high];
}

/** A few round numbers from exactly one to the other, or those between them if that is not possible. */
export function ticksFrom(low: number, high: number): number[] {
  const span = high - low;
  if (!Number.isFinite(span) || span < 1e-300) return [low, high];
  const isRound = (one: number) => Math.abs(one - Math.round(one)) < 1e-9;
  const size = 10 ** Math.floor(Math.log10(span));
  // The widest steps that meet both ends, and at least two of them.
  const unit = [5, 4, 3, 2.5, 2, 1].flatMap((one) => [one * size, (one * size) / 10]).sort((a, b) => b - a)
    .find((unit) => span / unit > 1.5 && span / unit < 5.5 && isRound(low / unit) && isRound(high / unit));
  return unit === undefined ? ticksIn(low, high, 5, false) : steps(Math.round(low / unit), Math.round(high / unit), unit);
}

/** Round numbers between these two, at most so many. */
export function ticksIn(low: number, high: number, most: number, isWhole: boolean): number[] {
  const span = high - low;
  if (!Number.isFinite(span) || span < 1e-300 || most < 2) return [];
  for (const unit of unitsOf(span / most)) {
    if (isWhole && unit < 1) continue;
    const from = Math.ceil(low / unit - 1e-9);
    const to = Math.floor(high / unit + 1e-9);
    if (to - from < most) return steps(from, to, unit);
  }
  return [];
}

const unitsOf = (least: number) => [1, 2, 2.5, 5, 10, 20].map((one) => one * 10 ** Math.floor(Math.log10(least)));

const steps = (from: number, to: number, unit: number) =>
  Array.from({ length: to - from + 1 }, (_, i) => Number(((from + i) * unit).toPrecision(14)));

/** All in the same way, with as many digits as it takes to tell them apart. */
export function tickWords(ticks: number[]): string[] {
  const large = Math.max(...ticks.map(Math.abs));
  const isFar = large >= 1e15 || large < 1e-4;
  const words = (digits: number) => ticks.map((tick) => {
    if (isFar) return tick === 0 ? "0" : tick.toExponential(digits - 1);
    return write(tick, large >= 10_000
      ? { notation: "compact", maximumFractionDigits: digits }
      : { maximumFractionDigits: digits + 4 });
  });
  let digits = 2;
  while (digits < 16 && new Set(words(digits)).size < ticks.length) digits += 1;
  return words(digits);
}
