// In which order somebody wants to see the rows of a table, and which of them. The table itself
// stays as it is.

import { dayIn, type Span } from "../parts/days.ts";
import { count, type Step } from "../state.ts";
import { cellWords, kindOf } from "./kinds.ts";

export type Column = { name: string; type: string };

export type Sort = { column: string; down: boolean };

/** What a value of one column has to be. */
export type Filter = {
  column: string;
  /** The type of the column. */
  type: string;
  /** One of these. Nothing stands for a value that is not there. */
  among?: (string | null)[];
  /** As it was typed. */
  from?: string;
  to?: string;
  has?: string;
};

export type Sift = { sort: Sort | null; filters: Filter[]; search: string };

export const NOTHING: Sift = { sort: null, filters: [], search: "" };

export const isNothing = ({ sort, filters, search }: Sift) => !sort && filters.length === 0 && !search.trim();

/** Whether some rows can be missing. */
export const isPart = ({ filters, search }: Sift) => filters.length > 0 || search.trim() !== "";

/** What a table is called, and where it is from. */
export type Title = { name: string; from: string };

/** Data is called like its file. A result has its own name if its step has several. */
export function titleOf({ kind, name, file, results }: Pick<Step, "kind" | "name" | "file" | "results">, result: string): Title {
  if (kind !== "data") return { name: results.length > 1 ? result : name, from: file ? `from ${file}` : "" };
  const parts = (file ?? "").split(/[\\/]/);
  const own = parts.pop();
  return { name: own || name, from: parts.length > 0 ? `in ${parts.join("/")}` : "" };
}

type Size = { columns: Column[]; more_columns: number; all_rows?: number | null; fits?: number | null };

/** How large a table is, or how much of it fits. Not everybody knows how many rows there are. */
export function sizeWords(sift: Sift, { columns, more_columns, all_rows, fits }: Size): string {
  const wide = count(columns.length + more_columns, "column");
  if (typeof all_rows !== "number") return wide;
  const long = count(all_rows, "row");
  return isPart(sift) && typeof fits === "number" ? `${fits.toLocaleString("en")} of ${long}` : `${long}, ${wide}`;
}

/** With each click: the smallest first, the largest first, and as it is in the table. */
export function nextSort(sort: Sort | null, column: string): Sort | null {
  if (sort?.column !== column) return { column, down: false };
  return sort.down ? null : { column, down: true };
}

/** What somebody can say about a column: from where to where, or which values. */
export function wayOf({ type }: { type: string }): "number" | "day" | "values" {
  if (kindOf(type).isNumber) return "number";
  // Not a list of them.
  return /^(DATE$|TIMESTAMP)/i.test(type) && !type.endsWith("]") ? "day" : "values";
}

const NUMBER = /^[-+]?(\d+\.?\d*|\.\d+)(e[-+]?\d+)?$/i;
const DAY = /^\d{4}(-\d\d(-\d\d( \d\d:\d\d(:\d\d)?)?)?)?$/;

/** As the server reads it. Nothing if it is no number or day, such as while one types it. */
export function endOf(text: string, way: "number" | "day"): string | null {
  const plain = way === "number" ? text.replace(/[,\s]/g, "") : text.trim().replace("T", " ");
  return (way === "number" ? NUMBER : DAY).test(plain) ? plain : null;
}

/** The filters with this one, which can say nothing any more. */
export function withFilter(filters: Filter[], filter: Filter): Filter[] {
  const { column, among, from, to, has } = filter;
  const isEmpty = among === undefined && !from?.trim() && !to?.trim() && !has?.trim();
  const at = filters.findIndex((one) => one.column === column);
  if (isEmpty) return filters.filter((_, i) => i !== at);
  return at < 0 ? [...filters, filter] : filters.map((one, i) => (i === at ? filter : one));
}

/** With the days of the calendar. An end that means the same day as before stays as it was typed. */
export function withDays(filter: Filter, days: Span): Filter {
  const endAs = (day: string | null, typed = "") => (day === dayIn(typed) ? typed : (day ?? ""));
  return { ...filter, from: endAs(days.from, filter.from), to: endAs(days.to, filter.to) };
}

/** The values that stay after a click on one of them. Nothing if it is all of them. */
export function toggled(all: (string | null)[], among: (string | null)[] | undefined, value: string | null) {
  const now = new Set(among ?? all);
  if (!now.delete(value)) now.add(value);
  return all.every((one) => now.has(one)) ? undefined : all.filter((one) => now.has(one));
}

/** What the server is asked. An end that is only half typed does not count yet. */
export function questionOf({ sort, filters, search }: Sift) {
  return {
    sort,
    search: search.trim(),
    filters: filters.flatMap(({ column, type, among, from = "", to = "", has = "" }) => {
      const way = wayOf({ type });
      const [start, end] = way === "values" ? [null, null] : [endOf(from, way), endOf(to, way)];
      const question = {
        ...(among && { among }),
        ...(start !== null && { from: start }),
        ...(end !== null && { to: end }),
        ...(has.trim() && { has: has.trim() }),
      };
      return Object.keys(question).length > 0 ? [{ column, ...question }] : [];
    }),
  };
}

/** What somebody does with a table, and what the button for it says. */
export type Deed = { words: string; column?: string; button: string };

export const filtering = (column: string): Deed => ({ words: "Filtering by", column, button: "Filter" });

/** The change from one to the next. */
export function deedOf(before: Sift, { sort, filters, search }: Sift): Deed {
  const isNew = sort && (sort.column !== before.sort?.column || sort.down !== before.sort.down);
  if (isNew) return { words: "Sorting by", column: sort.column, button: "Sort" };
  if (search.trim() !== before.search.trim()) return { words: "Searching", button: "Search" };
  const changed = filters.find((filter) => !before.filters.includes(filter)) ?? filters[0];
  return changed ? filtering(changed.column) : { words: "This", button: "Go on" };
}

/** How a value is called that nobody could see. */
export const valueWords = (value: string | null) => (value === null ? "empty" : value.trim() === "" ? "blank text" : value);

/** More than these would not fit in a line. */
const MOST = 2;

/** Such as `visitors: from 4,000,000`. */
export function filterWords({ column, type, among, from = "", to = "", has = "" }: Filter): string {
  const way = wayOf({ type });
  const words = (text: string) => {
    const end = way === "values" ? null : endOf(text, way);
    return end === null ? null : cellWords(end, { name: column, type });
  };
  const [start, end] = [words(from), words(to)];
  const more = among && among.length > MOST ? ` and ${among.length - MOST} more` : "";
  const parts = [
    among && (among.length === 0 ? "none" : among.slice(0, MOST).map(valueWords).join(", ") + more),
    has.trim() && `with “${has.trim()}”`,
    start && end ? `${start} to ${end}` : start ? `from ${start}` : end ? `up to ${end}` : "",
  ];
  return `${column}: ${parts.filter(Boolean).join(", ") || "…"}`;
}
