// At the top right: runs everything that is out of date, and stops it.

import { useRef } from "./react.ts";
import type { Runs } from "./runs.ts";
import { runAllWords, type State } from "./state.ts";

export function RunButton({ state, runs }: { state: State; runs: Runs }) {
  const { run, last_run } = state;
  const { start, stop, isSending } = runs;
  const { words, isOff } = runAllWords(state);
  const main = useRef<HTMLButtonElement>(null);
  return (
    <div className="side">
      <div className="buttons">
        {/* Not where the other one is, or a second click would stop what the first began. */}
        {run && (
          <button
            type="button"
            className="plain"
            disabled={run.is_stopping}
            onClick={() => {
              // This button goes away, and whoever uses the keyboard should not get lost.
              main.current!.focus();
              stop();
            }}
          >
            {run.is_stopping ? "Stopping" : "Stop"}
          </button>
        )}
        {/* Not `disabled`, because that would take the focus away while it runs. */}
        <button
          ref={main}
          type="button"
          className="go"
          aria-disabled={isOff || isSending}
          onClick={() => isOff || start({ step: null })}
        >
          {words}
        </button>
      </div>
      <p className="soft small" role="status">
        {runs.said ?? sayOf(run, last_run)}
      </p>
      {!run && last_run?.notice && <p className="tone-note small">{last_run.notice}</p>}
    </div>
  );
}

function sayOf(run: State["run"], last: State["last_run"]): string {
  if (run) return run.has_started ? "" : "Looking at the data first.";
  return last?.words ?? "";
}
