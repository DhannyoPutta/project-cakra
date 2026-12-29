// Two runs next to each other, or one and the project now: what was changed, and what that
// did to the results.

import { useServer } from "../at.ts";
import { useFile, useLoad } from "../load.ts";
import { sentence } from "../panel/Panel.tsx";
import { nameOf, type Changed, type Other } from "../compare/different.ts";
import { Different, Lines, Values, type Names } from "../compare/Parts.tsx";
import { Button } from "../parts/Button.tsx";
import { List as Choosing } from "../parts/List.tsx";
import { Message } from "../parts/Message.tsx";
import { Box } from "../parts/Section.tsx";
import { isAllSame, whenOf, type Compared, type List, type Pair } from "./history.ts";
import type { History } from "./useHistory.ts";

type Props = {
  pair: Pair;
  list: List;
  history: History;
  /** Changes whenever the project can have changed. */
  version: string;
};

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
    <Choosing
      words={words}
      value={String(chosen)}
      all={[...(hasNow ? [{ value: "null", words: "now" }] : []), ...all.map(({ id, at }) => ({ value: String(id), words: whenOf(at).whole }))]}
      onPick={(value) => onPick(value === "null" ? null : Number(value))}
    />
  );
  return (
    <div className="history parts">
      <div className="pair">
        {pick("The first run", one, false, (id) => history.compare({ one: id!, other }))}
        and
        {pick("The second run", other, true, (id) => history.compare({ one, other: id }))}
        <Button kind="text" onClick={() => history.compare(null)}>All runs</Button>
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
      {has_mistakes && <Message is="note">The project has mistakes now, so only its files are compared.</Message>}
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

function File({ file, only, lines }: Changed) {
  const said = { before: "This file is only in the first one.", now: "This file is only in the second one." };
  return (
    <Box title={<span className="code">{file}</span>}>
      {lines ? <Lines lines={lines} /> : <p className="soft">{only ? said[only] : "It is no text, so its lines cannot be compared."}</p>}
    </Box>
  );
}

type Shown = { other: Other; version: string; pair: Pair; names: Names };

function Result({ other, version, pair, names }: Shown) {
  const { is, shows } = other;
  // Some pictures are texts too, and nobody wants to compare those by their lines.
  const isPicture = shows === "picture" && (is === "other" || is === "files" || is === "lines");
  const pictures = isPicture ? <Pictures other={other} version={version} pair={pair} names={names} /> : null;
  return <Different other={other} names={names} pictures={pictures} />;
}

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
