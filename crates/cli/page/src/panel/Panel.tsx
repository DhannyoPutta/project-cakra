// One area next to the cards: its tabs, and what the open one says about the chosen card, such
// as its result, its code or why it would run. Everything from the project is shown as text
// and never as HTML.

import "./panel.css";
import type { Changes, Send } from "../change.ts";
import { Code, Saved, type Edits } from "../code/Code.tsx";
import { isThen } from "../history/history.ts";
import { StepThen, StoryThen } from "../history/Then.tsx";
import type { Turn } from "../knobs/knobs.ts";
import { useLoad } from "../load.ts";
import { memo, useId, useRef, type Pressed, type ReactNode } from "../react.ts";
import { useServer } from "../at.ts";
import { count, gradeOf, type State, type Step } from "../state.ts";
import { Story } from "../story/Story.tsx";
import { Tag } from "../Tag.tsx";
import { TerminalBody, type Terminal } from "../terminal/Terminal.tsx";
import { isOfProject, openIn, type OfStep, type Tab } from "./areas.ts";
import type { Bar } from "./Areas.tsx";
import { Results } from "./Results.tsx";
import { Safe } from "../Safe.tsx";
import { Setup } from "./Setup.tsx";

/** What a file with data has nothing for, and why. */
const NOT_OF_DATA: Partial<Record<Tab, string>> = {
  Code: "a file with data, so it has no code",
  Output: "a file with data. It does not run, so it prints nothing",
  Why: "a file with data, so it never has to run",
};

/** A step, and how often the project was looked at when it was like this, or which earlier run
 * it is from. While the project has mistakes, the step is the last good one, and only its code
 * is newer. */
export type Seen = Step & { times: number | string; timesOfCode: number };

/** Runs the step that is open. Nothing if there is nothing to run. */
export type RunThis = { words: string; isOff: boolean; start: () => void } | null;

/** Shows another step. */
export type Open = (step: string, tab: OfStep) => void;

type Props = {
  /** Nothing while nobody knows the steps. Then only the tabs of the project are there. */
  step: Seen | null;
  state: State;
  runThis: RunThis;
  bar: Bar;
  /** What was open last comes first. */
  order: Tab[];
  /** Opens a tab in the area with these. */
  pick: (tab: Tab, tabs: Tab[]) => void;
  terminal: Terminal;
  /** What stands in the scratchpad. */
  scratchpad: ReactNode;
  views: ReactNode;
  history: ReactNode;
  proposals: ReactNode;
  edits: Edits;
  /** What somebody types as stories, and how they begin. */
  telling: Edits;
  stories: State["stories"];
  changes: Pick<Changes, "send" | "is"> & { turn: Turn };
  open: Open;
};

/** Also another one after a look at the project, because a mistake there can be over then. */
const storyOf = ({ timesOfCode }: Seen, story: State["stories"][string] | undefined) =>
  `${timesOfCode} ${story?.version ?? ""} ${story?.trouble ?? ""}`;

/** What there is for a step in an area with these tabs, and what shows. */
export function shownIn(step: Step | null, all: Tab[], order: Tab[]): { there: Tab[]; tabs: Tab[]; tab: Tab } {
  const there = step?.kind === "data" ? all.filter((tab) => !(tab in NOT_OF_DATA)) : all;
  const tabs = there.length > 0 ? there : all;
  return { there, tabs, tab: openIn(tabs, order)! };
}

export function Panel({ step, state, runThis, bar, order, pick, terminal, scratchpad, views, history, proposals, edits, telling, stories, changes, open }: Props) {
  const { there, tabs, tab } = shownIn(step, bar.tabs, order);
  const id = useId();
  const list = useRef<HTMLDivElement>(null);
  const goOn = (event: Pressed) => {
    const by = { ArrowRight: 1, ArrowLeft: -1 }[event.key];
    if (by === undefined) return;
    const next = (tabs.indexOf(tab) + by + tabs.length) % tabs.length;
    pick(tabs[next]!, bar.tabs);
    focusOn(next);
  };
  const focusOn = (tab: number) =>
    list.current!.querySelectorAll<HTMLElement>("[role=tab]")[tab]!.focus();
  // It stands before the tabs if there is only this row.
  const isFirst = bar.isAlone || bar.isHidden;
  const name = step && <h2 className={isFirst ? "code" : "code who"}>{step.name}</h2>;
  const body = () => {
    if (step && there.length === 0) return <Note><span className="code">{step.name}</span> is {NOT_OF_DATA[tab]}.</Note>;
    if (tab === "Terminal") return <TerminalBody terminal={terminal} onLeave={() => focusOn(tabs.indexOf(tab))} />;
    if (tab === "Scratchpad") return scratchpad;
    if (tab === "Views") return views;
    if (tab === "History") return history;
    if (tab === "Proposals") return proposals;
    if (!step) return null;
    if (tab === "Story") {
      return isThen(state)
        ? <StoryThen step={step.name} state={state} />
        : <Story key={step.name} step={step.name} state={state} edits={telling} version={storyOf(step, stories[step.name])} />;
    }
    if (isThen(state)) return <StepThen tab={tab} step={step} state={state} />;
    return <Body tab={tab} step={step} state={state} runThis={runThis} edits={edits} send={changes.send} turn={changes.turn} open={open} />;
  };
  return (
    <section className="panel step" aria-label={step && isFirst ? step.name : step && !isOfProject(tab) ? `${tab} of ${step.name}` : tab}>
      <header onPointerDown={bar.onPointerDown} onClick={bar.onClick}>
        {isFirst && name}
        {!bar.isHidden && (
          <div ref={list} className="tabs" role="tablist" onKeyDown={goOn}>
            {tabs.map((name) => (
              <button
                key={name}
                className={name === tabs.find(isOfProject) ? "apart" : undefined}
                type="button"
                role="tab"
                id={`${id}-${name}`}
                data-tab={name}
                aria-selected={name === tab}
                aria-controls={`${id}-body`}
                tabIndex={name === tab ? 0 : -1}
                onClick={() => pick(name, bar.tabs)}
                onPointerDown={(event) => bar.onTakeTab(event, name)}
                onContextMenu={(event) => bar.onMenu(event, name)}
              >
                {name}
              </button>
            ))}
          </div>
        )}
        <span className="end">
          {step && !isThen(state) && (isFirst || bar.tabs.includes("Result")) && <About step={step} />}
          {step && (tab === "Code" || tab === "Story") && !isThen(state) && there.length > 0 && !bar.isHidden && (
            <p className="about soft" role="status">
              <Saved edits={tab === "Code" ? edits : telling} step={step.name} />
            </p>
          )}
          {tab === "Setup" && !isThen(state) && !bar.isHidden && (
            <p className="about soft" role="status">
              {{ saved: "Saved", saving: "Saving…", refused: "" }[changes.is]}
            </p>
          )}
          {!isFirst && !isOfProject(tab) && name}
          {bar.buttons(tab)}
        </span>
      </header>
      {!bar.isHidden && (
        <div
          key={isOfProject(tab) ? tab : `of ${step?.name}`}
          className={tab === "Terminal" ? "body terminal" : "body"}
          role="tabpanel"
          id={`${id}-body`}
          aria-labelledby={`${id}-${tab}`}
          // So that the arrow keys can scroll it.
          tabIndex={tab === "Terminal" ? -1 : 0}
        >
          <Safe key={isOfProject(tab) ? tab : `${tab} ${step?.name}`}>{body()}</Safe>
        </div>
      )}
    </section>
  );
}

type BodyProps = { tab: Exclude<OfStep, "Story">; step: Seen; state: State; runThis: RunThis; edits: Edits; send: Send; turn: Turn; open: Open };

/** Not again for every size that the area has while its edge is dragged. */
const Body = memo(function Body({ tab, step, state, runThis, edits, send, turn, open }: BodyProps) {
  switch (tab) {
    case "Result":
      return <Results step={step} state={state} runThis={runThis} />;
    case "Code":
      return <Code step={step.name} edits={edits} version={String(step.timesOfCode)} />;
    case "Setup":
      return <Setup step={step} state={state} send={send} turn={turn} open={open} />;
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
      {text === null && !isSaid(instead ?? "", message) && <Note>{sentence(instead ?? "")}</Note>}
      {text !== null && !isSaid(text, message) && <pre>{text}</pre>}
    </>
  );
}

/** Whether the message at the top has all of it already. */
const isSaid = (text: string, message = ""): boolean => {
  const plain = (text: string) => text.replace(/\s+/g, " ").trim().replace(/\.$/, "");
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
