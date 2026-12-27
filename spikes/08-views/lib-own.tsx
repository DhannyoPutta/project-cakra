// The third way: a list of parts, each checked by hand.
import React from "react"; import * as P from "./parts";
const TEXT = "text", NUMBER = "number", COLOUR = ["blue", "orange"];
const SHAPES: Record<string, { part: any; needs: Record<string, any>; may?: Record<string, any> }> = {
  title: { part: P.Title, needs: { text: TEXT } }, words: { part: P.Words, needs: { text: TEXT } }, value: { part: P.Value, needs: { from: TEXT, label: TEXT } },
  line: { part: P.Line, needs: { from: TEXT, x: TEXT, y: TEXT }, may: { colour: COLOUR } }, table: { part: P.Table, needs: { from: TEXT }, may: { rows: NUMBER } } };
const fits = (kind: any, v: unknown) => Array.isArray(kind) ? kind.includes(v) : kind === TEXT ? typeof v === "string" : typeof v === "number";
/** A table of TOML as `[[part]]` with one property a line: text, number. Enough for this trial. The program would use its own TOML reader. */
export function read(text: string) {
  const parts: { line: number; props: Record<string, unknown> }[] = [], errors: string[] = [];
  text.split("\n").forEach((raw, i) => { const row = raw.trim(); if (!row || row.startsWith("#")) return; if (row === "[[part]]") return void parts.push({ line: i + 1, props: Object.create(null) });
    const found = /^(\w+) = (.+)$/.exec(row); try { parts.at(-1)!.props[found![1]!] = JSON.parse(found![2]!); } catch { errors.push(`line ${i + 1}: cannot be read`); } });
  const good = parts.filter(({ line, props }) => { const { show, ...rest } = props; const shape = Object.hasOwn(SHAPES, String(show)) ? SHAPES[String(show)] : null;
    if (!shape) return errors.push(`line ${line}: there is no part ${show}`), false;
    const before = errors.length; for (const key of Object.keys(shape.needs)) if (!(key in rest)) errors.push(`line ${line}: ${show} needs ${key}`);
    for (const [key, v] of Object.entries(rest)) { const kind = shape.needs[key] ?? shape.may?.[key]; if (!kind) errors.push(`line ${line}: ${show} has no ${key}`); else if (!fits(kind, v)) errors.push(`line ${line}: ${key} cannot be ${v}`); }
    return errors.length === before; });
  return { good, errors };
}
export function View({ text, onErrors }: any) { const { good, errors } = React.useMemo(() => read(text), [text]); React.useEffect(() => onErrors(errors), [errors]);
  return <div>{good.map(({ line, props: { show, ...rest } }) => { const Part = SHAPES[String(show)]!.part; return <Part key={line} {...rest} />; })}</div>; }
