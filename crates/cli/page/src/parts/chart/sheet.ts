// A table to read: what the pointer finds in it, and how somebody wants it to look. Knows nothing of
// the page.

import { wordsAt } from "./axes.ts";
import { amountIn, amountOf } from "./colours.ts";
import type { Sheet, SheetCell } from "./figure.ts";
import { numberFormat, type Written } from "./format.ts";
import type { Look } from "./look.ts";
import type { Told } from "./plot.ts";
import { rangeWords } from "./scaled.ts";
import { numberWords, rowsOf } from "./words.ts";

/** Which cell, and in it which bar of a small histogram: `2-0-5`. */
export type Key = string;
export const keyOf = (...at: number[]): Key => at.join("-");

export const writtenIn = ({ format }: Sheet): Written => (format ? numberFormat(format) : numberWords);

/** All that says more than what stands there, from left to right and then down. */
export function keysOf({ rows }: Sheet): Key[] {
  return rows.flatMap(({ cells }, row) => cells.flatMap((cell, at) => {
    if (cell.is === "bins") return cell.bins.map((_, i) => keyOf(row, at, i));
    return cell.said ? [keyOf(row, at)] : [];
  }));
}

export function tellOf(sheet: Sheet, key: Key): Told | null {
  const [row, at, bar] = key.split("-").map(Number) as [number, number, number?];
  const { name, cells } = sheet.rows[row] ?? {};
  const cell = cells?.[at];
  if (name === undefined || !cell) return null;
  const written = writtenIn(sheet);
  if (cell.is === "bins") {
    const bin = cell.bins[bar ?? 0];
    if (!bin) return null;
    const { across } = cell;
    const words = across.is === "time" ? [bin.from, bin.to].map((at) => wordsAt(across, [])(at, true)).join(" to ") : rangeWords(bin, across, () => "");
    return { head: `${name} ${words}`, rows: bin.said.flatMap((one) => rowsOf(one)) };
  }
  const head = sheet.heads[at + 1]?.name ?? "";
  return { head: head === "" ? name : `${name}, ${head}`, rows: (cell.said ?? []).flatMap((one) => rowsOf(one, written)) };
}

/** What stands behind an amount, and the colour of the words on it. */
export function paintsOf({ rows, amounts }: Sheet): (cell: Extract<SheetCell, { is: "amount" }>) => { fill: string; ink: string } {
  if (!amounts) return ({ strength }) => amountOf("main", strength);
  const all = rows.flatMap(({ cells }) => cells.flatMap((cell) => (cell.is === "amount" ? [cell.value] : [])));
  const ramp = { from: amounts.from ?? Math.min(0, ...all), to: amounts.to ?? Math.max(...all) };
  return ({ value }) => amountIn(ramp, amounts, value);
}

/** With other names, another order and another way to write. What is not there ends in `missed`. */
export function styledSheet(sheet: Sheet, { names = {}, order = [], format, amounts }: Look, missed: Set<string>): { sheet: Sheet; isLess: boolean } {
  const heads = sheet.heads.map(({ name }) => name);
  const rows = sheet.rows.map(({ name }) => name);
  const known = new Set([...heads, ...rows]);
  for (const name of [...order, ...Object.keys(names)]) if (!known.has(name)) missed.add(name);
  /** The old places in their new order. All of them, if none is meant. What is `fixed` stays at its end. */
  const places = (all: string[], first: number, last: number) => {
    const meant = [...new Set(order)].map((name) => all.indexOf(name)).filter((at) => at >= first && at < last);
    const own = meant.length > 0 ? meant : all.map((_, i) => i).slice(first, last);
    return [...all.map((_, i) => i).slice(0, first), ...own, ...all.map((_, i) => i).slice(last)];
  };
  const down = places(rows, 0, sheet.rows.at(-1)?.kind === "all" ? rows.length - 1 : rows.length);
  const right = places(heads, 1, sheet.heads.at(-1)?.is_all ? heads.length - 1 : heads.length);
  const nameOf = (name: string) => (Object.hasOwn(names, name) ? names[name]! : name);
  return {
    isLess: down.length < rows.length || right.length < heads.length,
    sheet: {
      ...sheet, ...(format !== undefined && { format }), ...(amounts && { amounts }),
      heads: right.map((at) => ({ ...sheet.heads[at]!, name: nameOf(heads[at]!) })),
      rows: down.map((at) => {
        const row = sheet.rows[at]!;
        return { ...row, name: nameOf(row.name), cells: right.slice(1).map((at) => row.cells[at - 1]!) };
      }),
    },
  };
}
