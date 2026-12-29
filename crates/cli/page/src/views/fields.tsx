// What the forms of a card have in common: a name with its fields, and choosing tables and
// columns of the project.

import { useServer } from "../at.ts";
import { useLoad } from "../load.ts";
import type { Rows } from "../panel/Table.tsx";
import { TextField } from "../parts/Field.tsx";
import { List, type Choice } from "../parts/List.tsx";
import { useEffect, useRef, type ReactNode } from "../react.ts";
import type { State } from "../state.ts";
import { isNumber as hasNumbers, isThere, sourceOf, versionOf, type Column } from "./views.ts";

export const Row = ({ words, children }: { words: string; children: ReactNode }) => (
  <div className="row">
    <span className="soft">{words}</span>
    <div>{children}</div>
  </div>
);

type SelectProps = {
  words: string;
  value: string | null;
  all: readonly string[];
  /** What stands there if nothing is chosen. Without it, something has to be. */
  none?: string | undefined;
  onPick: (one: string | null) => void;
};

/** What was chosen stays, also if it is not there now. */
export function Select({ words, value, all, none, onPick }: SelectProps) {
  const choices: Choice[] = all.map((one) => ({ value: one }));
  if (value !== null && value !== "" && !all.includes(value)) choices.unshift({ value });
  if (none !== undefined) choices.unshift({ value: "", words: none });
  return <List isCode words={words} value={value ?? ""} all={choices} onPick={(one) => onPick(one || null)} />;
}

type ColumnProps = Omit<SelectProps, "all"> & {
  known: Column[] | null;
  /** Only those with numbers. */
  isNumber?: boolean;
};

/** Before the first run nobody knows the columns, and one can type the name. */
export const ColumnOf = ({ words, value, known, isNumber = false, none, onPick }: ColumnProps) =>
  known
    ? <Select words={words} value={value} none={none} all={known.filter((one) => !isNumber || hasNumbers(one)).map(({ name }) => name)} onPick={onPick} />
    : <TextField isCode className="short" words={words} hint={none ?? "column"} value={value ?? ""} onType={(name) => onPick(name || null)} />;

/** The columns of a table. Nothing as long as nobody knows them. */
export function useColumns(from: string, state: State): Column[] | null {
  const { read } = useServer();
  const source = sourceOf(from, state.steps ?? []);
  const isKnown = source !== null && isThere(source);
  const what = JSON.stringify([from, isKnown && versionOf(source.step, state)]);
  const { value } = useLoad(what, async (signal) => {
    if (!isKnown) return null;
    const { step, result } = source;
    const { columns } = await read<Rows>(step.name, "rows", { most: 1, ...(result && { result }) }, signal);
    return { from, columns };
  });
  return value?.from === from ? value.columns : null;
}

/** The same, and calls `fill` when they are known, or when `what` is another one. It gets whether
 * somebody chose another table since then. */
export function useFill(from: string, state: State, what: string, fill: (columns: Column[], isOther: boolean) => void) {
  const known = useColumns(from, state);
  const isOther = useRef(false);
  useEffect(() => {
    if (!known) return;
    fill(known, isOther.current);
    isOther.current = false;
  }, [known, what]);
  const isOtherNow = () => {
    isOther.current = true;
  };
  return { known, isOtherNow };
}
