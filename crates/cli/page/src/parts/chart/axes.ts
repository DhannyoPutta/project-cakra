// The two scales of a chart: where a number or a day stands on it, and what is written beside it.

import type { Axis } from "./figure.ts";
import { numberFormat, percentFormat, timeFormat } from "./format.ts";
import { cutTo, wideOf, widestOf } from "./letters.ts";
import { least, most, scaleOf, type Scale } from "./paths.ts";
import { type Label } from "./plot.ts";
import { numberWords, placeWords, ticksFrom, ticksIn, ticksOf, tickWords, timeWords, yearOf } from "./words.ts";

export const WIDEST_BAR = 24;
/** A name is not cut to fewer letters than this. */
const SHORTEST = 6;
/** Every so many numbers stand below a chart if there is no room for all, and at most so many. */
const STEPS = [2, 3, 5, 6, 10, 12, 20, 25, 50, 100];
const MOST_WORDS = 8;

export type Up = { ticks: number[]; words: string[]; from: number; to: number };

/** The numbers beside a chart. Somebody can want other ends, and then the scale ends exactly there.
 * Shares are percentages too, and always go from 0 to 100. */
export function upOf(axis: Axis, values: number[], isShare: boolean, hasBars: boolean, isPercent = isShare): Up {
  const own = isShare ? { from: null, to: null } : endsOf(axis);
  const all = [...values, ...(axis.ticks ?? [])].filter((value) => !axis.is_log || value > 0);
  const lowest = isShare ? 0 : own.from ?? (all.length > 0 ? least(all) : 1);
  const low = own.to !== null && lowest >= own.to ? own.to - (Math.abs(own.to) || 1) : lowest;
  const high = Math.max(low, isShare ? 100 : own.to ?? (all.length > 0 ? most(all) : 1));
  const round = axis.is_log ? tensOf(low, high, hasBars && own.from === null) : ticksOf(low, high);
  const [from, to] = [own.from ?? round[0]!, own.to ?? round.at(-1)!];
  const isRound = own.from === null && own.to === null;
  const wanted = axis.ticks ?? (isRound || axis.is_log ? round : ticksFrom(from, to));
  const ticks = wanted.filter((tick) => tick >= from && tick <= to);
  const words = axis.format ? ticks.map((isPercent ? percentFormat : numberFormat)(axis.format)) : axis.is_log ? ticks.map(numberWords) : tickWords(ticks);
  return { ticks, words: words.map((word) => (isShare && !axis.format ? `${word}%` : word)), from, to };
}

/** Where somebody wants a scale to end. One of tens never comes to 0, so it cannot end there. */
function endsOf(axis: Axis): { from: number | null; to: number | null } {
  if (axis.is === "words") return { from: null, to: null };
  const [from, to] = [axis.from ?? null, axis.to ?? null].map((end) => (axis.is_log && end !== null && end <= 0 ? null : end));
  return { from: from!, to: to! };
}

/** Each ten times as large as the one before, or with a few between them if there is only one step.
 * `isBelow` leaves room below the smallest one, so that its bar can be seen. */
function tensOf(low: number, high: number, isBelow: boolean): number[] {
  const [least, most] = [low, high].map((value) => Math.max(value, Number.MIN_VALUE)) as [number, number];
  const near = Math.log10(least);
  const from = isBelow ? Math.ceil(near - 1e-9) - 1 : Math.floor(near + 1e-9);
  const to = Math.max(from + 1, Math.ceil(Math.log10(most) - 1e-9));
  const power = (at: number) => Number((10 ** at).toPrecision(14));
  if (to - from === 1) return [1, 2, 5, 10].map((times) => Number((times * power(from)).toPrecision(14)));
  const every = Math.ceil((to - from) / 5);
  const all = Array.from({ length: Math.floor((to - from) / every) + 1 }, (_, i) => power(from + i * every));
  // It has to go as far as the largest one.
  return (to - from) % every === 0 ? all : [...all, power(to)];
}

/** Where a value stands. On a scale of tens, what is not above zero stands at its beginning. */
export function placed(isLog: boolean | undefined, low: number, high: number, from: number, to: number): Scale {
  if (!isLog || low <= 0) return scaleOf(low, high, from, to);
  const own = scaleOf(Math.log10(low), Math.log10(high), from, to);
  return (value) => own(Math.log10(value > 0 ? value : low));
}

export function acrossOf(axis: Axis, ats: number[], right: number, bars: number[][], columns: number, bins: { from: number; to: number }[], room = 3) {
  if (axis.is === "words") {
    const slot = right / Math.max(1, axis.words.length);
    return { slot, from: 0, to: axis.words.length - 1, xOf: (at: number) => (at + 0.5) * slot };
  }
  const isLog = axis.is === "number" && axis.is_log;
  const every = [...ats, ...bins.flatMap(({ from, to }) => [from, to])];
  const above = isLog ? every.filter((at) => at > 0) : every;
  const all = above.length > 0 ? above : every;
  const own = endsOf(axis);
  // A bar that begins at 0 or below has no beginning on a scale of tens, so it gets one step of it.
  const isOpen = isLog && bins.some(({ from, to }) => from <= 0 && to > 0);
  const from = own.from ?? least(all) / (isOpen ? 10 : 1);
  const to = Math.max(from, own.to ?? most(all));
  if (bins.length > 0) return { slot: right, from, to, xOf: placed(isLog, from, to, 0, right) };
  if (from === to) return { slot: right, from, to, xOf: () => right / 2 };
  // Only between bars and boxes, because a line next to them can have many more places.
  const places = [...new Set(bars.flat().map((at) => at / 2))].sort((a, b) => a - b);
  let gap = to / 2 - from / 2;
  for (let i = 1; i < places.length; i += 1) gap = Math.min(gap, places[i]! - places[i - 1]!);
  // Room for half of the bars on each side, and for the end of a line.
  const share = gap / (to / 2 - from / 2);
  const side = bars.length > 0 ? Math.min((right * share) / (1 + share) / 2, (WIDEST_BAR * columns) / 2) : room;
  return { slot: (right - 2 * side) * share, from, to, xOf: placed(isLog, from, to, side, right - side) };
}

/** What a place from left to right is called. Without the year if `isFull` is not so and all have
 * the same one. */
export function wordsAt(axis: Axis, ats: number[], isPercent = false): (at: number, isFull: boolean) => string {
  // A point can stand a little beside its word.
  if (axis.is === "words") return (at) => axis.words[Math.round(at)] ?? "";
  if (axis.is === "number") return axis.format ? (isPercent ? percentFormat : numberFormat)(axis.format) : placeWords;
  const hasYears = ats.length > 0 && yearOf(ats[0]!) !== yearOf(ats.at(-1)!);
  // All of them would look the same.
  const isFine = ats.length > 0 && most(ats) - least(ats) < 60_000;
  const own = axis.format === undefined ? null : timeFormat(axis.format);
  // The box beside the pointer always says the whole day.
  return (at, isFull) => (own && !isFull ? own(at) : timeWords(at, axis.is_day, isFull || hasYears, isFine));
}

type Room = { from: number; to: number; slot: number; right: number; y: number };

/** Round numbers, each of a few words, or only the first and the last. */
export function belowOf(axis: Axis, ats: number[], { from, to, slot, right, y }: Room, middleOf: Scale, placeOf: (at: number, isFull: boolean) => string): Label[] {
  const half = (words: string) => wideOf(words) / 2;
  const inside = (x: number, words: string): Label => {
    if (x - half(words) < 0) return { x: 0, y, words, anchor: "start" };
    return x + half(words) > right ? { x: right, y, words, anchor: "end" } : { x, y, words, anchor: "middle" };
  };
  if (axis.ticks) {
    // Those that would cover the one before are left out.
    let end = -Infinity;
    return axis.ticks.filter((tick) => tick >= from && tick <= to).sort((a, b) => a - b).flatMap((tick) => {
      const words = placeOf(tick, false);
      const x = Math.max(half(words), Math.min(right - half(words), middleOf(tick)));
      if (x - half(words) < end + 4) return [];
      end = x + half(words);
      return [inside(middleOf(tick), words)];
    });
  }
  if (axis.is === "number") {
    /** Small ones are written together, like those that go up, unless they have a format or a sign. */
    const wordsOf = (ticks: number[]) => {
      const words = ticks.map((tick) => placeOf(tick, false));
      const isPlain = !axis.is_log && ticks.every((tick, i) => Math.abs(tick) < 1 && words[i] === placeWords(tick));
      return isPlain ? tickWords(ticks) : words;
    };
    // The ends themselves can have many more digits than what is written.
    const finest = axis.is_log ? [from, to] : ticksIn(from, to, 6, axis.is_whole);
    const longest = widestOf([...wordsOf(finest), "000"]) + 16;
    const ticks = axis.is_log ? upOf(axis, [from, to], false, false).ticks : ticksIn(from, to, Math.min(axis.is_whole ? 10 : 6, Math.floor(right / longest)), axis.is_whole);
    // A whole number stands below the middle of its own bar, and the last edge has none.
    const own = ticks.filter((tick) => middleOf(tick) <= right && (!axis.is_log || tick >= from));
    const words = wordsOf(own);
    if (own.length > 1) return own.map((tick, i) => inside(middleOf(tick), words[i]!));
  }
  if (axis.is === "words") {
    // Cut words are enough to tell the groups apart, and the box beside the pointer has all of them.
    const room = slot - 4;
    const all = axis.words.map((word) => (room < SHORTEST * wideOf("n") ? word : cutTo(word, room)));
    if (all.every((word) => wideOf(word) <= room) && new Set(all).size === new Set(axis.words).size) {
      return all.map((words, i) => ({ x: middleOf(i), y, words, anchor: "middle" }));
    }
    // Between two numbers everybody can guess the others, such as hours. Between two names nobody can.
    if (axis.words.every((word) => /^\d+$/.test(word))) {
      const longest = widestOf(axis.words);
      // At the edges they move inwards, towards the next one.
      const wide = longest + 8 + Math.max(0, (longest - slot) / 2);
      const every = STEPS.find((step) => step * slot >= wide && axis.words.length / step <= MOST_WORDS);
      if (every) return axis.words.flatMap((words, i): Label[] => (i % every === 0 ? [inside(middleOf(i), words)] : []));
    }
  }
  const [first, last] = [axis.is === "words" ? 0 : ats[0] ?? from, axis.is === "words" ? to : ats.at(-1) ?? to];
  if (first === last) return [inside(middleOf(first), placeOf(first, false))];
  const fits = right / 2 - 6;
  return [
    { x: 0, y, words: cutTo(placeOf(first, false), fits), anchor: "start" },
    { x: right, y, words: cutTo(placeOf(last, false), fits), anchor: "end" },
  ];
}

