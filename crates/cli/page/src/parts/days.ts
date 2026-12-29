// Days as texts such as 2026-03-31, for the calendar. It only calculates, and knows no time zone,
// because a day in a table has none.

const DAY = /^\d{4}-\d\d-\d\d/;

/** The day at the beginning of a text. Nothing if there is none, or no such day. */
export function dayIn(text: string): string | null {
  const day = DAY.exec(text.trim())?.[0];
  return day !== undefined && moved(day, 0) === day ? day : null;
}

/** So many days later. */
export function moved(day: string, by: number): string {
  const at = new Date(`${day}T00:00:00Z`);
  at.setUTCDate(at.getUTCDate() + by);
  return Number.isNaN(at.getTime()) ? "" : at.toISOString().slice(0, 10);
}

export const monthOf = (day: string): string => day.slice(0, 7);

export function monthAfter(month: string, by: number): string {
  const [year, number] = month.split("-").map(Number) as [number, number];
  const at = new Date(Date.UTC(2000, number - 1 + by, 1));
  at.setUTCFullYear(year + at.getUTCFullYear() - 2000);
  return monthOf(at.toISOString());
}

/** The same day in another month, or its last one if it is shorter. */
export function inMonth(day: string, month: string): string {
  const last = moved(`${monthAfter(month, 1)}-01`, -1);
  const same = `${month}-${day.slice(8)}`;
  return same > last ? last : same;
}

/** Whole weeks from Monday on, with all days of the month. */
export function weeksOf(month: string): string[] {
  const first = `${month}-01`;
  // Sunday is 0.
  const before = (new Date(`${first}T00:00:00Z`).getUTCDay() + 6) % 7;
  const days = Number(moved(`${monthAfter(month, 1)}-01`, -1).slice(8));
  return Array.from({ length: Math.ceil((before + days) / 7) * 7 }, (_, i) => moved(first, i - before));
}

export type Span = { from: string | null; to: string | null };

/** After a click on a day: the first one begins, the second one ends, and the third begins anew. */
export function clicked({ from, to }: Span, day: string): Span {
  return from === null || to !== null || day < from ? { from: day, to: null } : { from, to: day };
}

const MONTHS = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];

export const monthWords = (month: string): string => `${MONTHS[Number(month.slice(5)) - 1]} ${month.slice(0, 4)}`;

export const dayWords = (day: string): string => `${Number(day.slice(8))} ${monthWords(monthOf(day))}`;
