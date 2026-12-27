// Two versions next to each other: the lines of a file, the rows of a table, or two values.
// Everything stands in something with the class `parts`.

import "./parts.css";
import { Named } from "../Named.tsx";
import { sentence } from "../panel/Panel.tsx";
import type { ReactNode } from "../react.ts";
import { nameOf, type Line, type Other, type Value } from "./different.ts";

/** What the two are called above their values. */
export type Names = { before: string; now: string };

export const Box = ({ title, children }: { title: ReactNode; children: ReactNode }) => (
  <section className="box">
    <h3>{title}</h3>
    {children}
  </section>
);

const SIGNS = { same: " ", gone: "-", new: "+", cut: "…", more: "…" };
const READ = { same: null, gone: "Only before: ", new: "Only now: ", cut: null, more: null };

export const Lines = ({ lines }: { lines: Line[] }) => (
  <pre className="lines">
    {lines.map(({ is, text }, i) => (
      <span key={i} data-is={is}>
        <i aria-hidden="true">{SIGNS[is]}</i> {READ[is] && <span className="unseen">{READ[is]}</span>}{text}
        {"\n"}
      </span>
    ))}
  </pre>
);

/** How a result differs. `pictures` are both of a chart, if somebody has them. */
export function Different({ other, names, pictures = null }: { other: Other; names: Names; pictures?: ReactNode }) {
  const { is, words, notes, lines, more = 0 } = other;
  const isShown = pictures === null;
  return (
    <>
      {pictures}
      {is === "table" && <Rows other={other} names={names} />}
      {is === "values" && (
        <Values values={[{ step: other.step, result: other.result ?? "output", before: other.before!, now: other.now!, is_same: false }]} names={names} />
      )}
      {isShown && lines && <Lines lines={lines} />}
      {isShown && more > 0 && lines && <p className="soft">{more.toLocaleString("en")} more lines are different.</p>}
      {isShown && words && <p className="soft">{sentence(words)}</p>}
      {notes.map((note, i) => <p key={i} className="soft"><Named text={sentence(note)} /></p>)}
    </>
  );
}

const cell = (value: string | null | undefined) => value ?? <span className="soft">empty</span>;

/** Some of the rows that differ. A single column stands under the names of the two runs. */
function Rows({ other: { key = [], columns = [], are_numbers = [], rows = [] }, names }: { other: Other; names: Names }) {
  if (rows.length === 0) return null;
  const isOne = columns.length === 1;
  const classOf = (at: number) => (are_numbers[at] ? "number" : undefined);
  return (
    <div className="few">
      <table>
        <thead>
          {!isOne && (
            <tr>
              {key.map((name) => <th key={name} />)}
              {columns.map((name) => <th key={name} scope="colgroup" colSpan={2}>{name}</th>)}
            </tr>
          )}
          <tr>
            {key.map((name, i) => <th key={name} scope="col" className={classOf(i)}>{name}</th>)}
            {columns.flatMap((name, i) => [names.before, names.now].map((run, side) => (
              <th key={`${name} ${side}`} scope="col" className={classOf(key.length + i)} title={name}>{run}</th>
            )))}
          </tr>
        </thead>
        <tbody>
          {rows.map((row, i) => (
            <tr key={i}>
              {key.map((name, j) => <td key={name} className={classOf(j)}>{cell(row.key?.[j])}</td>)}
              {columns.flatMap((name, j) => [row.before, row.now].map((cells, side) => (
                <td key={`${name} ${side}`} className={classOf(key.length + j)}>
                  {cells ? cell(cells[j]) : <span className="soft">no row</span>}
                </td>
              )))}
            </tr>
          ))}
        </tbody>
      </table>
    </div>
  );
}

export const Values = ({ values, names }: { values: Value[]; names: Names }) => (
  <div className="few">
    <table>
      <thead>
        <tr><th /><th scope="col">{names.before}</th><th scope="col">{names.now}</th></tr>
      </thead>
      <tbody>
        {values.map((value) => (
          <tr key={nameOf(value)}>
            <th scope="row">{nameOf(value)}</th>
            <td>{value.before}</td>
            <td className={value.is_same ? undefined : "tone-note"}>{value.now}</td>
          </tr>
        ))}
      </tbody>
    </table>
  </div>
);
