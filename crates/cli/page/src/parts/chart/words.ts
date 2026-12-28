// How numbers, days and values are written in a chart, and which numbers stand beside it.

import type { Said, Val } from "./figure.ts";

/** A formatter is slow to make and quick to use, and a chart writes the same way often. */
const makers = new Map<string, Intl.NumberFormat>();

function write(value: number, options: Intl.NumberFormatOptions): string {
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
export const placeWords = (value: number) =>
  Math.abs(value) >= 1e15 ? value.toExponential(2) : write(value, { useGrouping: false, maximumFractionDigits: 6 });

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

const MONTHS = [
  "January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December",
];

/** `28 November 2026`, and with the time if it is not only about days. The year can be left out
 * where all have the same. */
export function timeWords(time: number, isDay: boolean, hasYear = true): string {
  // Farther away than a browser can say.
  if (Math.abs(time) > 8.64e15) return placeWords(time);
  const at = new Date(time);
  const day = `${at.getUTCDate()} ${MONTHS[at.getUTCMonth()]}${hasYear ? ` ${at.getUTCFullYear()}` : ""}`;
  if (isDay) return day;
  const clock = at.toISOString().split("T")[1]!;
  return `${day}, ${clock.slice(0, clock.startsWith(":00", 5) ? 5 : 8)}`;
}

export const yearOf = (time: number) => (Math.abs(time) > 8.64e15 ? time : new Date(time).getUTCFullYear());

const sharesOf = ({ count, all }: { count: number; all: number }) => (all === 0 ? "none" : percentWords((count / all) * 100));

/** In a sentence or a cell. */
export function valueWords(value: Val): string {
  if (typeof value === "string") return value;
  if (typeof value === "number") return numberWords(value);
  if ("percent" in value) return percentWords(value.percent);
  if ("from" in value) return `${numberWords(value.from)} to ${numberWords(value.to)}`;
  if ("time" in value) return timeWords(value.time, value.is_day);
  return `${numberWords(value.count)} of ${numberWords(value.all)} (${sharesOf(value)})`;
}

/** `1 row` and `1,200 rows` */
export const countWords = (count: number, one: string) => `${numberWords(count)} ${one}${count === 1 ? "" : "s"}`;

/** The rows of the box beside the pointer. A percentage always comes with its count. */
export const rowsOf = ({ name, value }: Said): { name: string; words: string }[] =>
  typeof value === "object" && "count" in value
    ? [
        { name, words: `${numberWords(value.count)} of ${numberWords(value.all)}` },
        { name: `Share of ${value.of}`, words: sharesOf(value) },
      ]
    : [{ name, words: valueWords(value) }];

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
