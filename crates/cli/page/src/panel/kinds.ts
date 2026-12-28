// The kinds of columns in plain words, and how their values are shown.

import { separated } from "../state.ts";

const WHOLE = /^U?(TINY|SMALL|BIG|HUGE)?INT(EGER)?$/;
const NUMBER = /^(DOUBLE|FLOAT|REAL|DECIMAL\(.*\))$/;

const WORDS: Record<string, string> = {
  VARCHAR: "text",
  DATE: "date",
  TIME: "time",
  BOOLEAN: "yes or no",
  BLOB: "bytes",
  UUID: "id",
  JSON: "json",
};

export function kindOf(type: string): { word: string; isNumber: boolean } {
  const large = type.toUpperCase();
  if (WHOLE.test(large)) return { word: "whole number", isNumber: true };
  if (NUMBER.test(large)) return { word: "number", isNumber: true };
  if (large.endsWith("]")) return { word: "list", isNumber: false };
  if (large.startsWith("TIMESTAMP")) return { word: "date and time", isNumber: false };
  return { word: WORDS[large] ?? type.toLowerCase(), isNumber: false };
}

/** Numbers that are the name of something, such as 10001. */
const isName = (column: string) => /(^|[_\s-])id$/i.test(column) || /[a-z]I[dD]$/.test(column);

/** A value as somebody reads it, such as 1,284,003. */
export const cellWords = (value: string, { name, type }: { name: string; type: string }): string =>
  kindOf(type).isNumber && !isName(name) ? separated(value) : value;
