// Days as texts such as 2026-03-31, for the calendar. It only calculates, and knows no time zone,
// because a day in a table has none.

const DAY = /^\d{4}-\d\d-\d\d/;

/** The day at the beginning of a text. Nothing if there is none, or no such day. */
export function dayIn(text: string): string | null {
  const day = DAY.exec(text.trim())?.[0];
  return day !== undefined && moved(day, 0) === day ? day : null;
}

/** No calendar has a day before the first one, and later ones have a year with five digits. */
const [FIRST, LAST] = ["0001-01-01", "9999-12-31"].map((day) => Date.parse(day)) as [number, number];

/** So many days later, but never beyond the first and the last one. */
export function moved(day: string, by: number): string {
  const at = new Date(`${day}T00:00:00Z`);
  at.setUTCDate(at.getUTCDate() + by);
  if (Number.isNaN(at.getTime())) return "";
  return new Date(Math.max(FIRST, Math.min(LAST, at.getTime()))).toISOString().slice(0, 10);
}

export const monthOf = (day: string): string => day.slice(0, 7);

export function monthAfter(month: string, by: number): string {
  const [year, number] = month.split("-").map(Number) as [number, number];
  // Counted from the first month there is.
  const at = Math.max(0, Math.min(9999 * 12 - 1, (year - 1) * 12 + number - 1 + by));
  return `${String(Math.floor(at / 12) + 1).padStart(4, "0")}-${String((at % 12) + 1).padStart(2, "0")}`;
}

function lastOf(month: string): string {
  const at = new Date(`${month}-01T00:00:00Z`);
  at.setUTCMonth(at.getUTCMonth() + 1, 0);
  return at.toISOString().slice(0, 10);
}

/** The same day in another month, or its last one if it is shorter. */
export function inMonth(day: string, month: string): string {
  const last = lastOf(month);
  const same = `${month}-${day.slice(8)}`;
  return same > last ? last : same;
}

/** Whole weeks from Monday on, with all days of the month. The very last one ends early. */
export function weeksOf(month: string): string[] {
  const first = `${month}-01`;
  // Sunday is 0.
  const before = (new Date(`${first}T00:00:00Z`).getUTCDay() + 6) % 7;
  const days = Number(lastOf(month).slice(8));
  const all = Array.from({ length: Math.ceil((before + days) / 7) * 7 }, (_, i) => moved(first, i - before));
  return [...new Set(all)];
}

export type Span = { from: string | null; to: string | null };

/** After a click on a day. It changes one end, and the next click the other one: `began` is the
 * first day if the last click chose it. A last day before the first one goes. */
export function clicked({ from, to }: Span, day: string, began: string | null): Span {
  if (from !== null && day >= from && (to === null || began === from)) return { from, to: day };
  return { from: day, to: to !== null && to < day ? null : to };
}

const MONTHS = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];

export const monthWords = (month: string): string => `${MONTHS[Number(month.slice(5)) - 1]} ${month.slice(0, 4)}`;

export const dayWords = (day: string): string => `${Number(day.slice(8))} ${monthWords(monthOf(day))}`;
