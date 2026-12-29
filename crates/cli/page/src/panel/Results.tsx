// What a step gave: tables, texts, pictures and pages.

import { useFile, useLoad } from "../load.ts";
import { useServer } from "../at.ts";
import { isThen, whyNothingThen } from "../history/history.ts";
import { ageOf, large, noResultYet, SOON, waitsForRun, type Result, type State, type Step } from "../state.ts";
import { Button } from "../parts/Button.tsx";
import { Empty, Message } from "../parts/Message.tsx";
import { Note, sentence, versionOf, type RunThis, type Seen } from "./Panel.tsx";
import { Table } from "./Table.tsx";

type Props = { step: Seen; result: Result };

export function Results({ step, state, runThis }: { step: Seen; state: State; runThis: RunThis }) {
  const there = step.results.filter(({ is_there }) => is_there);
  const mistake = step.mistake && <pre className="tone-extreme">{step.mistake.message}</pre>;
  if (there.length > 0) {
    // Only one of several ways can be wrong.
    return <>{mistake}<All step={step} results={there} /></>;
  }
  const old = step.results.filter(({ is_old }) => is_old);
  // An earlier run is over, so nothing comes any more.
  if (isThen(state)) {
    return (
      <>
        <Note>{whyNothingThen(step)}</Note>
        {old.length > 0 && <div className="old"><All step={step} results={old} /></div>}
      </>
    );
  }
  const { is } = step.standing;
  const age = ageOf(step);
  // What goes on now matters more than how old the result is.
  const isQuiet = step.mistake === null && (is === "would_run" || is === "may_run") && !waitsForRun(state, step);
  const why = !step.mistake && !(isQuiet && step.old) && (waitsForRun(state, step) ?? whyNothing(step, old.length > 0));
  const said = (why || age) && (
    <>
      {why && <p>{why}</p>}
      {age && <p><span className="tone-note">{age.word}</span> {age.why}</p>}
    </>
  );
  const act = runThis && !step.mistake && (
    <Button
      kind={old.length > 0 ? "plain" : "main"}
      isLow={old.length > 0}
      isOff={runThis.isOff}
      onClick={(event) => {
        // The button goes away when it runs.
        event.currentTarget.closest<HTMLElement>(".body")!.focus();
        runThis.start();
      }}
    >
      {runThis.words}
    </Button>
  );
  if (old.length > 0) {
    return (
      <>
        {mistake}
        {(said || act) && <Message is={is === "failed" ? "wrong" : "note"} acts={act}>{said}</Message>}
        <div className="old"><All step={step} results={old} /></div>
      </>
    );
  }
  return (
    <>
      {mistake}
      {(said || act) && <Empty part={is === "running" ? step.standing.progress?.part : undefined} isFailed={is === "failed"} act={act}>{said}</Empty>}
    </>
  );
}

function All({ step, results }: { step: Seen; results: Result[] }) {
  const isOnly = step.results.length === 1;
  return results.map((result) => (
    <div key={result.name} className="result">
      {/* These say it themselves. */}
      {!isOnly && result.shows !== "text" && result.shows !== "rows" && <h3 className="code">{result.name}</h3>}
      <Shown step={step} result={result} />
    </div>
  ));
}

function whyNothing(step: Step, hasOld: boolean): string {
  const { standing } = step;
  switch (standing.is) {
    case "failed":
      return hasOld
        ? "It failed. Output says why. This is the result from before."
        : "It failed, so there is no result. Output says why.";
    case "running": {
      const { progress } = standing;
      // Without a count, `more` can be the last line that it printed.
      const far = progress
        ? [progress.done, progress.more.trim()].filter(Boolean).join(", ")
        : standing.more;
      return `${large(standing.word)}.${far.trim() && ` ${sentence(large(far))}`} The result appears here.`;
    }
    case "elsewhere":
      return "It may be running in a terminal. The result appears here.";
    case "waiting":
      return SOON;
    case "up_to_date":
      return "It is done. The result appears here.";
    case "stopped":
      return "Stopped before it finished, so there is no result.";
    case "cannot_run":
      return `It cannot run: ${sentence(standing.more)}`;
    case "not_run":
      return `It did not run: ${sentence(standing.more)}`;
    case "skipped":
      return `It was skipped, so there is no result: ${sentence(standing.more)}`;
    case "inside":
      return `No result of its own: it ${sentence(standing.more)}`;
    default:
      return noResultYet(step);
  }
}

function Shown({ step, result }: Props) {
  switch (result.shows) {
    case "rows":
      return <Table step={step} result={result} />;
    case "text":
      return <Text step={step} result={result} />;
    case "picture":
      return <Picture step={step} result={result} />;
    case "page":
      return <Page step={step} result={result} />;
    case "file":
      return <Note>{`A file that the board cannot show (${result.type}).`}</Note>;
    case "nothing":
      return <Note>A folder. The board cannot show it yet.</Note>;
  }
}

const whatOf = ({ step, result }: Props) => `${result.name} ${versionOf(step)}`;

function Text(props: Props) {
  const { step, result } = props;
  const { read } = useServer();
  type Read = { text: string; has_more: boolean };
  const { value, problem } = useLoad(whatOf(props), (signal) =>
    read<Read>(step.name, "text", { result: result.name }, signal),
  );
  if (problem) return <Note>{sentence(problem)}</Note>;
  if (!value) return null;
  if (result.type === "value" || result.type === "choice") {
    return (
      <p className="value">
        <span className="soft">{result.name}:</span> <b className="code">{value.text}</b>
      </p>
    );
  }
  return (
    <>
      {step.results.length > 1 && <h3 className="code">{result.name}</h3>}
      <pre>{value.text}</pre>
      {value.has_more && <Note>Only the start of it.</Note>}
    </>
  );
}

function Picture(props: Props) {
  const { step, result } = props;
  const { fetchFile } = useServer();
  const { address, problem } = useFile(whatOf(props), (signal) =>
    fetchFile(step.name, result.name, signal),
  );
  if (problem) return <Note>{sentence(problem)}</Note>;
  if (!address) return null;
  return <img className="picture" src={address} alt={`${result.name} of ${step.name}`} />;
}

/** A page can come from a stranger, so it gets a frame without scripts and without rights. */
function Page(props: Props) {
  const { step, result } = props;
  const { openPage } = useServer();
  const { value, problem } = useLoad(whatOf(props), (signal) =>
    openPage(step.name, result.name, signal),
  );
  if (problem) return <Note>{sentence(problem)}</Note>;
  if (!value) return null;
  return <iframe sandbox="" src={value} title={`${result.name} of ${step.name}`} />;
}
