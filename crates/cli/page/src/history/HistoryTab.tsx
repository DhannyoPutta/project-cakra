// The tab with the earlier runs: what changed from one to the next, how the values moved, and
// how much room their results take. A click shows the project as it was then.

import "./history.css";
import { sentence } from "../panel/Panel.tsx";
import { Fragment, useEffect, useState, type ReactNode } from "../react.ts";
import type { Piece, State } from "../state.ts";
import { theme } from "../theme.ts";
import { Compare } from "./Compare.tsx";
import { byDay, roomWords, whenOf, type List, type Row } from "./history.ts";
import type { History } from "./useHistory.ts";

type Props = { history: History; state: State };

export function HistoryTab({ history, state }: Props) {
  const { list, problem, refresh, pair } = history;
  // Also when a run begins, because it is in the list from then on.
  const isRunning = state.run !== null && !state.run.is_light;
  useEffect(() => {
    const stop = new AbortController();
    void refresh(stop.signal);
    return () => stop.abort();
  }, [state.looks, isRunning]);
  if (problem) return <p className="soft">{sentence(problem)}</p>;
  if (!list) return null;
  if (pair) return <Compare pair={pair} list={list} history={history} version={String(state.looks)} />;
  if (list.runs.length === 0) {
    const why = list.was_cleared ? "The history was cleared, and nothing has run since." : "This project has not run yet.";
    return <p className="soft">Every run is listed here, with what changed since the one before. {why}</p>;
  }
  return <Runs list={list} history={history} isRunning={isRunning || state.is_running_elsewhere} />;
}

function Runs({ list, history, isRunning }: { list: List; history: History; isRunning: boolean }) {
  const newest = list.runs[0]!.id;
  return (
    <div className="history">
      {byDay(list.runs).map(({ day, runs }) => (
        <section key={day} aria-label={day}>
          <h3 className="soft">{day}</h3>
          <ul>
            {runs.map((run) => (
              <One key={run.id} run={run} history={history} isRunning={isRunning && run.id === newest && !run.is_kept} />
            ))}
          </ul>
        </section>
      ))}
      <div className="below soft">
        <Limit list={list} history={history} />
        {list.has_more && (
          <button type="button" className="link" disabled={history.isSending} onClick={() => void history.more()}>Show older runs</button>
        )}
      </div>
    </div>
  );
}

function One({ run, history, isRunning }: { run: Row; history: History; isRunning: boolean }) {
  const { id, at, has_star, changes, bad, values } = run;
  const { time } = whenOf(at);
  const isShown = history.then?.past.id === id;
  const words = has_star ? "Do not keep this run for good" : "Keep this run for good";
  return (
    <li data-shown={isShown || undefined}>
      <button
        type="button"
        className="star"
        aria-pressed={has_star}
        aria-label={`${words}: ${time}`}
        title={words}
        onClick={() => void history.star(id, !has_star)}
      >
        <svg viewBox="0 0 16 16" aria-hidden="true"><path d={theme.signs.star} /></svg>
      </button>
      <button type="button" className="one-run" aria-current={isShown || undefined} onClick={() => void history.look(id)}>
        <span>{time}</span>
        <span>
          {between(changes.map((change, i) => <Pieces key={i} pieces={change} />))}
          {bad.length > 0 && <span className="tone-extreme bad">{bad.join(", ")}</span>}
        </span>
        <span className="soft">
          {values.map(({ name, before, now }) => (
            <span key={name} className="moved">
              {name} {before === null ? now : <>{before} → <b className="tone-note">{now}</b></>}
            </span>
          ))}
        </span>
        <span className="soft"><Cost run={run} isRunning={isRunning} /></span>
      </button>
    </li>
  );
}

function Cost({ run: { took, grade, is_kept }, isRunning }: { run: Row; isRunning: boolean }) {
  if (is_kept) return null;
  if (isRunning && took === null) return <span className="tone-medium">running</span>;
  if (took === null) return <span className="tone-note">broke off</span>;
  return <>{took}{grade && <>, <span className={`tone-${grade}`}>{grade}</span></>}</>;
}

const between = (all: ReactNode[]) => all.map((one, i) => <Fragment key={i}>{i > 0 && ", "}{one}</Fragment>);

const Pieces = ({ pieces }: { pieces: Piece[] }) =>
  pieces.map(({ text, is }, i) => <span key={i} className={is === "name" ? "code" : `is-${is}`}>{text}</span>);

function Limit({ list, history }: { list: List; history: History }) {
  const [text, setText] = useState<string | null>(null);
  const [why, setWhy] = useState<string | null>(null);
  const { room } = list;
  if (text === null) {
    return (
      <>
        <span className={room.is_over ? "tone-note" : undefined}>{roomWords(list)}</span>
        <button type="button" className="link" onClick={() => setText(room.limit ?? "none")}>Change the limit</button>
      </>
    );
  }
  const close = () => {
    setText(null);
    setWhy(null);
  };
  return (
    <form
      onKeyDown={(event) => event.key === "Escape" && close()}
      onSubmit={(event) => {
        event.preventDefault();
        void history.limit(text).then((why) => (why === null ? close() : setWhy(why)));
      }}
    >
      <label>
        Results of earlier runs may take{" "}
        <input className="field" value={text} autoFocus autoComplete="off" onChange={(event) => setText(event.target.value)} />
      </label>
      <button type="submit" className="go">Set the limit</button>
      <button type="button" className="link" onClick={close}>Cancel</button>
      <p className="small">
        {why
          ? <span className="tone-note" role="alert">{sentence(why)}</span>
          : "Such as 20 GB, or none. When it is full, what is quick to make again goes first. Runs with a star stay."}
      </p>
    </form>
  );
}
