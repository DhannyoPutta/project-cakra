// The panel next to the cards: the chosen card with its result, code, output and why it would
// run. Everything from the project is shown as text and never as HTML.

import "./panel.css";
import type { Changes, Send } from "../change.ts";
import { Code, Saved, type Edits } from "../code/Code.tsx";
import { useLoad } from "../load.ts";
import { memo, useId, useRef, useState, type Pressed, type ReactNode } from "../react.ts";
import { useServer } from "../at.ts";
import { count, gradeOf, type State, type Step } from "../state.ts";
import { Tag } from "../Tag.tsx";
import { TerminalBody, type Terminal } from "../terminal/Terminal.tsx";
import type { Bar } from "./Dock.tsx";
import { Results } from "./Results.tsx";
import { Setup } from "./Setup.tsx";

const TABS = ["Result", "Code", "Setup", "Output", "Why"] as const;
const OF_DATA = ["Result", "Setup"] as const;
export type OfStep = (typeof TABS)[number];
/** The last one belongs to the project and not to the step. */
type Tab = OfStep | "Terminal";

/** A step, and how often the project was looked at when it was like this. While the project has
 * mistakes, the step is the last good one, and only its code is newer. */
export type Seen = Step & { times: number; timesOfCode: number };

/** Runs the step that is open. Nothing if there is nothing to run. */
export type RunThis = { words: string; isOff: boolean; start: () => void } | null;

/** Shows another step. */
export type Open = (step: string, tab: OfStep) => void;

type Props = {
  step: Seen;
  state: State;
  runThis: RunThis;
  bar: Bar;
  terminal: Terminal;
  edits: Edits;
  changes: Changes;
  /** What is open at first. Nothing for what fits the step best. */
  first: OfStep | null;
  open: Open;
};

export function Panel({ step, state, runThis, bar, terminal, edits, changes, first, open }: Props) {
  const isData = step.kind === "data";
  const tabs: readonly Tab[] = [...(isData ? OF_DATA : TABS), "Terminal"];
  // If it failed, the reason is what one looks for.
  const [picked, pick] = useState<OfStep | null>(first);
  const ofStep = picked ?? (step.standing.is === "failed" ? "Output" : "Result");
  const tab: Tab = terminal.isOpen ? "Terminal" : ofStep;
  const setTab = (tab: Tab) => {
    terminal.setOpen(tab === "Terminal");
    if (tab !== "Terminal") pick(tab);
  };
  const id = useId();
  const list = useRef<HTMLDivElement>(null);
  const goOn = (event: Pressed) => {
    const by = { ArrowRight: 1, ArrowLeft: -1 }[event.key];
    if (by === undefined) return;
    const next = (tabs.indexOf(tab) + by + tabs.length) % tabs.length;
    setTab(tabs[next]!);
    focusOn(next);
  };
  const focusOn = (tab: number) =>
    list.current!.querySelectorAll<HTMLElement>("[role=tab]")[tab]!.focus();
  return (
    <section className="panel step" aria-label={step.name}>
      <header onPointerDown={bar.onPointerDown} onClick={bar.onClick}>
        <h2 className="code">{step.name}</h2>
        {!bar.isHidden && (
          <div ref={list} className="tabs" role="tablist" onKeyDown={goOn}>
            {tabs.map((name) => (
              <button
                key={name}
                className={name === "Terminal" ? "apart" : undefined}
                type="button"
                role="tab"
                id={`${id}-${name}`}
                aria-selected={name === tab}
                aria-controls={`${id}-body`}
                tabIndex={name === tab ? 0 : -1}
                onClick={() => setTab(name)}
              >
                {name}
              </button>
            ))}
          </div>
        )}
        <span className="end">
          <About step={step} />
          {tab === "Code" && !bar.isHidden && (
            <p className="about soft" role="status">
              <Saved edits={edits} step={step.name} />
            </p>
          )}
          {tab === "Setup" && !bar.isHidden && (
            <p className="about soft" role="status">
              {{ saved: "Saved", saving: "Saving…", refused: "" }[changes.is]}
            </p>
          )}
          {bar.buttons}
        </span>
      </header>
      {!bar.isHidden && (
        <div
          key={tab === "Terminal" ? "terminal" : "step"}
          className={tab === "Terminal" ? "body terminal" : "body"}
          role="tabpanel"
          id={`${id}-body`}
          aria-labelledby={`${id}-${tab}`}
          // So that the arrow keys can scroll it.
          tabIndex={tab === "Terminal" ? -1 : 0}
        >
          {tab === "Terminal"
            ? <TerminalBody terminal={terminal} onLeave={() => focusOn(tabs.length - 1)} />
            : <Body tab={tab} step={step} state={state} runThis={runThis} edits={edits} send={changes.send} open={open} />}
        </div>
      )}
    </section>
  );
}

type BodyProps = { tab: OfStep; step: Seen; state: State; runThis: RunThis; edits: Edits; send: Send; open: Open };

/** Not again for every size that the panel has while its edge is dragged. */
const Body = memo(function Body({ tab, step, state, runThis, edits, send, open }: BodyProps) {
  switch (tab) {
    case "Result":
      return <Results step={step} state={state} runThis={runThis} />;
    case "Code":
      return <Code step={step.name} edits={edits} version={String(step.timesOfCode)} />;
    case "Setup":
      return <Setup step={step} state={state} send={send} open={open} />;
    case "Output":
      return <Output step={step} />;
    case "Why":
      return <Why step={step} />;
  }
});

/** How heavy the step is, at the right of the row. */
function About({ step }: { step: Step }) {
  const { kind, weight, growth, rows } = step;
  if (kind === "data") return <p className="about soft">{rows !== null && count(rows, "row")}</p>;
  const by = { guess: "guess from its code", learned: "learned from its last run", plan: null };
  const said = weight && by[weight.by];
  return (
    <p className="about soft">
      {weight ? `${weight.work} of work` : <span className="tone-note">weight unknown</span>}{" "}
      {growth && <Tag>{growth}</Tag>}{" "}
      {said && <span className={weight.by === "guess" ? "tone-note" : ""}>{said}</span>}
    </p>
  );
}

/** Changes whenever something about the step did, and then its parts are read again. Not with
 * its progress, or a step that runs would be read all the time. */
export const versionOf = ({ name, times, standing: { is, more, message, ran_at }, results }: Seen) =>
  JSON.stringify([name, times, is, is === "running" ? "" : more, message, ran_at, results]);

export const Note = ({ children }: { children: ReactNode }) => <p className="soft">{children}</p>;

function Output({ step }: { step: Seen }) {
  type Read = { when: string | null; text: string | null; has_more: boolean; instead: string | null };
  const { read } = useServer();
  const { value, problem } = useLoad(`log ${versionOf(step)}`, (signal) =>
    read<Read>(step.name, "log", {}, signal),
  );
  const { is, message } = step.standing;
  if (problem) return <Note>{sentence(problem)}</Note>;
  if (!value) return null;
  const { when, text, has_more, instead } = value;
  return (
    <>
      {when && <p className="soft small">{when}</p>}
      {is === "failed" && message && <pre className="tone-extreme">{message}</pre>}
      {has_more && <Note>Only the end of it:</Note>}
      {text === null && <Note>{sentence(instead ?? "")}</Note>}
      {text !== null && !isSaid(text, message) && <pre>{text}</pre>}
    </>
  );
}

/** Whether the message at the top has all of it already. */
const isSaid = (text: string, message = ""): boolean => {
  const plain = (text: string) => text.replace(/\s+/g, " ").trim();
  return plain(text) !== "" && plain(message).includes(plain(text));
};

function Why({ step }: { step: Seen }) {
  const { read } = useServer();
  const { value, problem } = useLoad(`why ${versionOf(step)}`, (signal) =>
    read<{ text: string }>(step.name, "why", {}, signal),
  );
  const { unknown, slow, trouble, mistake } = step;
  const places = [...(slow?.places ?? []), ...(unknown?.place ? [unknown.place] : [])];
  return (
    <>
      {value && <p className="why">{sentence(value.text)}</p>}
      {problem && <Note>{sentence(problem)}</Note>}
      {trouble && <p className="tone-extreme">{sentence(trouble)}</p>}
      {/* That one is in Result. */}
      {unknown && !mistake && (
        <p>
          <span className="tone-note">Its weight is unknown.</span> {unknown.why}
        </p>
      )}
      {slow && (
        <p>
          <span className={`tone-${gradeOf(step)?.tone}`}>What makes it heavy:</span> {slow.why}
        </p>
      )}
      {places.map(({ at, code }) => (
        <pre key={at}>
          <span className="soft">{at}</span> {code}
        </pre>
      ))}
    </>
  );
}

/** The words of the server, as a sentence. */
export function sentence(text: string): string {
  const whole = text.trim();
  return whole === "" || /[.!?:…]$/.test(whole) ? whole : `${whole}.`;
}
