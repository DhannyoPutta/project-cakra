// A ready-made part that somebody chooses for a card, and what it takes. Which parts there are,
// and their settings, comes from the engine (`crates/engine/src/parts.rs`).

import { isNumber, isTime, type Column, type Show } from "./views.ts";

export type Takes =
  | { is: "table" | "images" | "numbers" | "column" | "number" | "yes" | "text" }
  | { is: "whole"; from: number; to: number }
  | { is: "one_of"; words: string[] };

export type Setting = { name: string; about: string; takes: Takes; is_needed: boolean };

export type PartKind = { name: string; title: string; group: string; about: string; settings: Setting[] };

type Value = Show["settings"][string];

const isColumn = ({ takes }: Setting) => takes.is === "numbers" || takes.is === "column";

/** The parts that have all these words, by group. Those with the words in their name come first. */
export function search(parts: PartKind[], words: string): [string, PartKind[]][] {
  const all = words.toLowerCase().split(/\s+/).filter(Boolean);
  const has = (...texts: string[]) => all.every((word) => texts.join(" ").toLowerCase().includes(word));
  const isNamed = ({ title, name }: PartKind) => has(title, name);
  const found = parts.filter((part) => has(part.title, part.name, part.group, part.about));
  const groups = new Map<string, PartKind[]>();
  for (const part of [...found.filter(isNamed), ...found.filter((part) => !isNamed(part))]) {
    groups.set(part.group, [...(groups.get(part.group) ?? []), part]);
  }
  return [...groups];
}

/** What a setting is called in the form. In the file it has its short name. */
const WORDS: Record<string, string> = { from: "Result", of: "Numbers", by: "Groups", with: "Other result", bins: "Bars", nth: "Which one", most: "How many" };

export const wordsFor = ({ name }: Setting) => WORDS[name] ?? (name[0]!.toUpperCase() + name.slice(1)).replaceAll("_", " ");

/** A part with nothing but its table. What is needed and not chosen yet is empty. What was said
 * for the part before it stays if this one takes the same. */
export function begin(part: PartKind, firsts: { table: string; images: string }, before: Show | null, old: PartKind | undefined): Show {
  const settings: Show["settings"] = {};
  for (const setting of part.settings) {
    const { name, takes, is_needed } = setting;
    const same = old?.settings.find((one) => one.name === name);
    const said = same && JSON.stringify(same.takes) === JSON.stringify(takes) ? before?.settings[name] : undefined;
    if (said !== undefined) settings[name] = said;
    else if (is_needed) settings[name] = takes.is === "table" || takes.is === "images" ? firsts[takes.is] : takes.is === "one_of" ? takes.words[0]! : "";
  }
  return { part: part.name, settings };
}

/** With this value for a setting. Nothing takes it out of the file, unless it is needed. */
export function withSetting(show: Show, { name, is_needed }: Setting, value: Value | null): Show {
  const { [name]: _, ...others } = show.settings;
  if (value === null || value === "") return { ...show, settings: is_needed ? { ...others, [name]: "" } : others };
  return { ...show, settings: { ...others, [name]: value } };
}

/** Gives the columns that are needed and that nobody chose, each another one. What somebody wrote
 * stays, also if it is not there now, unless they chose another table. */
export function fillSettings(show: Show, part: PartKind, known: Column[], isOther: boolean): Show {
  // As in SQL, capital letters do not matter.
  const isKnown = (value: Value | undefined) => known.some(({ name }) => name.toLowerCase() === String(value).toLowerCase());
  const settings = { ...show.settings };
  const columns = part.settings.filter(isColumn);
  if (isOther) {
    for (const { name } of columns) if (!isKnown(settings[name])) delete settings[name];
  }
  const used = new Set(columns.map(({ name }) => settings[name]));
  const take = (own: string, ...likes: ((column: Column) => boolean)[]) => {
    // Whoever calls a column `start` means that one.
    for (const like of [(column: Column) => likes[0]!(column) && column.name.toLowerCase() === own, ...likes]) {
      const found = known.find((column) => like(column) && !used.has(column.name));
      if (found) return found.name;
    }
    return "";
  };
  // First those with fewer columns to choose from.
  const needed = columns.filter(({ is_needed }) => is_needed);
  needed.sort((one, other) => Number(one.takes.is === "column") - Number(other.takes.is === "column"));
  for (const { name, takes } of needed) {
    if (settings[name]) continue;
    const found = takes.is === "numbers" ? take(name, isNumber) : take(name, isTime, (one) => !isNumber(one), () => true);
    settings[name] = found;
    used.add(found);
  }
  return { ...show, settings };
}

/** Whether it has all that it needs. */
export const isWholeShow = ({ settings }: Show) => Object.values(settings).every((value) => value !== "");
