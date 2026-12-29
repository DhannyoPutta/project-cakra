// How somebody wants numbers and days to be written, such as `$0,0.00` or `%d %b`. The engine
// checks the same words (`crates/engine/src/parts/look.rs`) before one comes here.

import { MONTHS, numberWords, placeWords, write } from "./words.ts";

export type Written = (value: number) => string;

/** One number written as `0`, `0.00` or `0,0`, with words around it. `%` counts in hundredths. */
export function numberFormat(format: string): Written {
  const [, before, whole, digits = "", behind] = /^([^0]*)(0,0|0)(?:\.(0+))?(.*)$/s.exec(format) ?? [];
  if (whole === undefined) return numberWords;
  const times = `${before}${behind}`.includes("%") ? 100 : 1;
  const options = { useGrouping: whole === "0,0", minimumFractionDigits: digits.length, maximumFractionDigits: digits.length };
  return (value) => {
    const words = write(Math.abs(value) * times, options);
    // Nothing is below zero if it is written as zero.
    return `${value < 0 && /[1-9]/.test(words) ? "-" : ""}${before}${words}${behind}`;
  };
}

/** The same for numbers that are percentages already, so 50 with `0%` is `50%`. */
export function percentFormat(format: string): Written {
  const written = numberFormat(format);
  return format.includes("%") ? (percent) => written(percent / 100) : written;
}

export const DAYS = ["Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday"];
const two = (number: number) => String(number).padStart(2, "0");

/** As `strftime` of Python and DuckDB does it. */
export function timeFormat(format: string): Written {
  return (time) => {
    if (Math.abs(time) > 8.64e15) return placeWords(time);
    const at = new Date(time);
    const [day, month, year, hour] = [at.getUTCDate(), at.getUTCMonth(), at.getUTCFullYear(), at.getUTCHours()];
    const signs: Record<string, () => string> = {
      d: () => two(day), e: () => String(day).padStart(2), m: () => two(month + 1),
      j: () => String(Math.floor((time - Date.UTC(year, 0, 1)) / 86_400_000) + 1).padStart(3, "0"),
      b: () => MONTHS[month]!.slice(0, 3), B: () => MONTHS[month]!,
      a: () => DAYS[at.getUTCDay()]!.slice(0, 3), A: () => DAYS[at.getUTCDay()]!,
      y: () => two(year % 100), Y: () => String(year),
      H: () => two(hour), I: () => two(hour % 12 || 12), M: () => two(at.getUTCMinutes()), S: () => two(at.getUTCSeconds()),
      p: () => (hour < 12 ? "AM" : "PM"), "%": () => "%",
    };
    return format.replace(/%(-?)(.)/g, (all, bare: string, sign: string) => {
      const words = signs[sign]?.() ?? all;
      return bare ? words.replace(/^[0 ]+(?=.)/, "") : words;
    });
  };
}
