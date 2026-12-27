// Two runs next to each other, or one and the project now: what was changed, and what that
// did to the results.

import { useServer } from "../at.ts";
import { useFile, useLoad } from "../load.ts";
import { sentence } from "../panel/Panel.tsx";
import type { ReactNode } from "../react.ts";
import {
  isAllSame, nameOf, whenOf, type Changed, type Compared, type Line, type List, type Other, type Pair, type Value,
} from "./history.ts";
import type { History } from "./useHistory.ts";

type Props = {
  pair: Pair;
  list: List;
  history: History;
  /** Changes whenever the project can have changed. */
  version: string;
};

/** What the two are called above their values. */
type Names = { before: string; now: string };

export function Compare({ pair: { one, other }, list, history, version }: Props) {
  const { get } = useServer();
  const about = { one, ...(other !== null && { other }) };
  const { value, problem } = useLoad(JSON.stringify([about, version]), (signal) =>
    get<Compared>("/history/compare", about, signal),
  );
  // The one that the board shows can be older than all that are in the list.
  const past = history.then?.past;
  const all = past && !list.runs.some(({ id }) => id === past.id) ? [...list.runs, past] : list.runs;
  const nameFor = (id: number | null) => {
    const run = all.find((run) => run.id === id);
    return run ? whenOf(run.at).short : id === null ? "Now" : `Run ${id}`;
  };
  const pick = (words: string, chosen: number | null, hasNow: boolean, onPick: (id: number | null) => void) => (
    <select
      className="field"
      aria-label={words}
      value={String(chosen)}
      onChange={(event) => onPick(event.target.value === "null" ? null : Number(event.target.value))}
    >
      {hasNow && <option value="null">now</option>}
      {all.map(({ id, at }) => <option key={id} value={id}>{whenOf(at).whole}</option>)}
    </select>
  );
  return (
    <div className="history">
      <div className="pair">
        {pick("The first run", one, false, (id) => history.compare({ one: id!, other }))}
        and
        {pick("The second run", other, true, (id) => history.compare({ one, other: id }))}
        <button type="button" className="link" onClick={() => history.compare(null)}>All runs</button>
      </div>
      {problem && <p className="soft">{sentence(problem)}</p>}
      {value && <Both version={version} compared={value} pair={{ one, other }} names={{ before: nameFor(one), now: nameFor(other) }} />}
    </div>
  );
}

function Both({ compared, version, pair, names }: { compared: Compared; version: string; pair: Pair; names: Names }) {
  const { files, values, results, has_mistakes } = compared;
  if (isAllSame(compared) && !has_mistakes) return <p>Nothing is different, and the results are the same.</p>;
  return (
    <>
      {has_mistakes && <p className="tone-note">The project has mistakes now, so only its files are compared.</p>}
      <div className="compared">
        <div className="did">
          {files.length === 0 && <Box title="Files"><p className="soft">No file is different.</p></Box>}
          {files.map((file) => <File key={file.file} {...file} />)}
        </div>
        {!has_mistakes && (
          <div className="came">
            {results.map((other) => (
              <Box key={nameOf(other)} title={<span className="code">{nameOf(other)}</span>}>
                <Result other={other} version={version} pair={pair} names={names} />
              </Box>
            ))}
            {values.length > 0 && <Box title="Values"><Values values={values} names={names} /></Box>}
            {results.length + values.length === 0 && <Box title="Results"><p className="soft">No result is different.</p></Box>}
          </div>
        )}
      </div>
    </>
  );
}

const Box = ({ title, children }: { title: ReactNode; children: ReactNode }) => (
  <section className="box">
    <h3>{title}</h3>
    {children}
  </section>
);

function File({ file, only, lines }: Changed) {
  const said = { before: "This file is only in the first one.", now: "This file is only in the second one." };
  return (
    <Box title={<span className="code">{file}</span>}>
      {lines ? <Lines lines={lines} /> : <p className="soft">{only ? said[only] : "It is no text, so its lines cannot be compared."}</p>}
    </Box>
  );
}

const SIGNS = { same: " ", gone: "-", new: "+", cut: "" };
const READ = { same: null, gone: "Only before: ", new: "Only now: ", cut: null };

const Lines = ({ lines }: { lines: Line[] }) => (
  <pre className="lines">
    {lines.map(({ is, text }, i) => (
      <span key={i} data-is={is}>
        {is === "cut" ? "…" : <><i aria-hidden="true">{SIGNS[is]}</i> {READ[is] && <span className="unseen">{READ[is]}</span>}{text}</>}
        {"\n"}
      </span>
    ))}
  </pre>
);

type Shown = { other: Other; version: string; pair: Pair; names: Names };

function Result({ other, version, pair, names }: Shown) {
  const { is, words, notes, shows, lines, more = 0 } = other;
  // Some pictures are texts too, and nobody wants to compare those by their lines.
  const isPicture = shows === "picture" && (is === "other" || is === "files" || is === "lines");
  return (
    <>
      {isPicture && <Pictures other={other} version={version} pair={pair} names={names} />}
      {is === "table" && <Rows other={other} names={names} />}
      {is === "values" && (
        <Values values={[{ step: other.step, result: other.result ?? "output", before: other.before!, now: other.now!, is_same: false }]} names={names} />
      )}
      {!isPicture && lines && <Lines lines={lines} />}
      {!isPicture && more > 0 && lines && <p className="soft">{more.toLocaleString("en")} more lines are different.</p>}
      {!isPicture && words && <p className="soft">{sentence(words)}</p>}
      {notes.map((note, i) => <p key={i} className="soft">{sentence(note)}</p>)}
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

const Values = ({ values, names }: { values: Value[]; names: Names }) => (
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

/** What a chart was and what it is. */
function Pictures({ other, version, pair, names }: Shown) {
  return (
    <div className="pictures">
      <Picture other={other} version={version} run={pair.one} name={names.before} />
      <Picture other={other} version={version} run={pair.other} name={names.now} />
    </div>
  );
}

type Drawn = { other: Other; version: string; run: number | null; name: string };

function Picture({ other: { step, result }, version, run, name }: Drawn) {
  const server = useServer();
  const { address, problem } = useFile(JSON.stringify([step, result, run, version]), (signal) =>
    (run === null ? server : server.asOf(run)).fetchFile(step, result, signal),
  );
  return (
    <figure>
      <figcaption className="soft">{name}</figcaption>
      {problem && <p className="soft">{sentence(problem)}</p>}
      {address && <img className="picture" src={address} alt={`${step}, ${name}`} />}
    </figure>
  );
}
