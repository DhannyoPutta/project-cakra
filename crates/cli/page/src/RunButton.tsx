// At the top right: runs everything that is out of date, and stops it.

import { useEffect, useRef, useState } from "./react.ts";
import type { Runs } from "./runs.ts";
import { needsYes, runAllWords, type State } from "./state.ts";

export function RunButton({ state, runs }: { state: State; runs: Runs }) {
  const { run, last_run } = state;
  const { start, stop, isSending } = runs;
  const { words, isOff } = runAllWords(state);
  const main = useRef<HTMLButtonElement>(null);
  const isLong = useIsLong(run);
  // What runs by itself is over before anyone could read about it.
  const seen = run?.is_light && !isLong ? null : run;
  return (
    <div className="side">
      <div className="buttons">
        {/* Not where the other one is, or a second click would stop what the first began. */}
        {seen && (
          <button
            type="button"
            className="plain"
            disabled={seen.is_stopping}
            onClick={() => {
              // This button goes away, and whoever uses the keyboard should not get lost.
              main.current!.focus();
              stop();
            }}
          >
            {seen.is_stopping ? "Stopping" : "Stop"}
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
      <label className="soft small">
        <input
          type="checkbox"
          checked={state.light.is_on}
          onChange={(event) => runs.turnLight(event.currentTarget.checked)}
        />
        Run light SQL automatically
      </label>
      {state.light.trouble && (
        <p className="tone-note small" title={state.light.hint ?? undefined}>{state.light.trouble}</p>
      )}
      {!state.light.trouble && needsYes(state) && (
        <p className="tone-note small">Paused: allow this project first.</p>
      )}
      <p className="soft small" role="status">
        {state.is_running_elsewhere ? ELSEWHERE : (runs.said ?? sayOf(seen, last_run))}
      </p>
      {!run && last_run?.notice && <p className="tone-note small">{last_run.notice}</p>}
    </div>
  );
}

const ELSEWHERE = "A run is in progress in a terminal. Stop it there with Ctrl-C.";

/** After so many milliseconds, one wants to know what goes on and how to stop it. */
const LONG = 2000;

function useIsLong(run: State["run"]): boolean {
  const [isLong, setLong] = useState(false);
  const isRunning = run !== null;
  useEffect(() => {
    setLong(false);
    if (!isRunning) return;
    const later = setTimeout(() => setLong(true), LONG);
    return () => clearTimeout(later);
  }, [isRunning]);
  return isLong;
}

function sayOf(run: State["run"], last: State["last_run"]): string {
  if (run?.is_light) return "Light SQL runs by itself.";
  if (run) return run.has_started ? "" : "Looking at the data first.";
  return last?.words ?? "";
}
