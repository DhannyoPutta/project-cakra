// What a step gave: tables, texts, pictures and pages.

import { useFile, useLoad } from "../load.ts";
import { fetchFile, openPage, read } from "../server.ts";
import { large, noResultYet, type Result, type Step } from "../state.ts";
import { Note, sentence, versionOf, type RunThis, type Seen } from "./Panel.tsx";
import { Table } from "./Table.tsx";

type Props = { step: Seen; result: Result };

export function Results({ step, runThis }: { step: Seen; runThis: RunThis }) {
  const there = step.results.filter(({ is_there }) => is_there);
  if (there.length === 0) {
    return (
      <>
        <Note>{whyNothing(step)}</Note>
        {runThis && (
          <button
            type="button"
            className="go"
            disabled={runThis.isOff}
            onClick={(event) => {
              // The button goes away when it runs.
              event.currentTarget.closest<HTMLElement>(".body")!.focus();
              runThis.start();
            }}
          >
            {runThis.words}
          </button>
        )}
      </>
    );
  }
  const isOnly = step.results.length === 1;
  return (
    <>
      {there.map((result) => (
        <div key={result.name} className="result">
          {!isOnly && result.shows !== "text" && <h3 className="code">{result.name}</h3>}
          <Shown step={step} result={result} />
        </div>
      ))}
    </>
  );
}

function whyNothing(step: Step): string {
  const { standing } = step;
  switch (standing.is) {
    case "failed":
      return "It failed, so there is no result. See Output.";
    case "running": {
      const { progress } = standing;
      // Without a count, `more` can be the last line that it printed.
      const far = progress
        ? [progress.done, progress.more.trim()].filter(Boolean).join(", ")
        : standing.more;
      return `${large(standing.word)}.${far.trim() && ` ${sentence(large(far))}`} The result appears here.`;
    }
    case "waiting":
      return "It runs in a moment. The result appears here.";
    case "up_to_date":
      return "It is done. The result appears here.";
    case "stopped":
      return "It was stopped, so there is no result.";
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
  const { value, problem } = useLoad(whatOf(props), (signal) =>
    openPage(step.name, result.name, signal),
  );
  if (problem) return <Note>{sentence(problem)}</Note>;
  if (!value) return null;
  return <iframe sandbox="" src={value} title={`${result.name} of ${step.name}`} />;
}
