// The kinds of columns in plain words.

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
