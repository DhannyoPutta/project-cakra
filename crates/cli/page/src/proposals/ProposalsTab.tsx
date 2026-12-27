// The tab with what agents propose: what it would do, which steps of it somebody wants, and
// the answer. Only one sentence in it is from the agent, and it is marked as that.

import "./proposals.css";
import { nameOf } from "../compare/different.ts";
import { Box, Different, Lines } from "../compare/Parts.tsx";
import { useLoad } from "../load.ts";
import { Named } from "../Named.tsx";
import { coded } from "../names.ts";
import { sentence } from "../panel/Panel.tsx";
import { Pieces, useReady, WantRows } from "../Question.tsx";
import { useEffect, useRef, useState, type ReactNode } from "../react.ts";
import { count, large, type State } from "../state.ts";
import { Tag } from "../Tag.tsx";
import "../views/views.css";
import { ViewCard, Wrong } from "../views/ViewCard.tsx";
import { differing, stepOf, usedBy, type Card, type View } from "../views/views.ts";
import {
  agoOf, alongWords, changesOf, codeWords, counted, earlierWords, filesOf, halfWords, hasMore, isWhole, kindOf, noRightsWords, resultWords,
  stayWords, stepWords, takenWords, topWords, workWords, type About, type FileOf, type Half, type ResultOf, type Shown, type StepOf,
  type Waiting, type Weight,
} from "./proposals.ts";
import type { Done, Proposing } from "./useProposals.ts";

/** At the top of the project, so that nobody misses it. */
export function ProposalsLine({ all, onLook }: { all: Waiting[]; onLook: () => void }) {
  const said = topWords(all);
  if (said === null) return null;
  return (
    <section className="panel proposals-line" aria-label="Proposals of your agent">
      <p role="status" className="tone-note">{said.words}</p>
      <button type="button" className="link" onClick={onLook}>{said.button}</button>
    </section>
  );
}

/** Also while the project has mistakes, because it can have them because of this. */
export const Halves = ({ halves }: { halves: Half[] }) => halves.map((half) => (
  <section key={`${half.name} ${half.before}`} className="panel small" role="alert">
    <span className="tone-note">!</span> <Named text={halfWords(half)} /> <span className="code">{half.before}</span>
  </section>
));

type Props = { proposing: Proposing; trouble: string | null; version: string; state: State };

export function ProposalsTab({ proposing, trouble, version, state }: Props) {
  const { all, shown, pick, look, isOther, done, forget } = proposing;
  useEffect(() => {
    if (shown !== null && !isOther) look(shown);
  }, [shown?.name]);
  return (
    <div className="proposals parts">
      {done && <Answered done={done} onClose={forget} />}
      {trouble && <p className="tone-note">{sentence(trouble)}</p>}
      {shown && (
        <div className="from">
          {all.length > 1 ? (
            <select className="field code" aria-label="Proposal" value={shown.name} onChange={(event) => pick(event.target.value)}>
              {all.map(({ name }) => <option key={name} value={name}>{name}</option>)}
            </select>
          ) : <h2 className="code">{shown.name}</h2>}
          {shown.at !== null && <span className="soft">from your agent, <Ago at={shown.at} /></span>}
        </div>
      )}
      {shown?.is_damaged && (
        <p>This proposal is damaged, so nobody can see what it would change. Ask your agent to propose it again.</p>
      )}
      {shown && !shown.is_damaged && <One key={shown.name} proposing={proposing} waiting={shown} version={version} state={state} />}
      {!shown && !done && !trouble && (
        <p className="soft">
          No proposal is waiting. An agent works on a copy of your project, and what it wants to change stands here until you take or refuse it.
        </p>
      )}
    </div>
  );
}

type OneProps = { proposing: Proposing; waiting: Waiting; version: string; state: State };

function One({ proposing, waiting, version, state }: OneProps) {
  const { fetch, wanted, isOther, look } = proposing;
  const { id } = waiting;
  const what = JSON.stringify([id, wanted]);
  // The old one stays until the new one is there, and must not be answered in that time.
  const { value, problem } = useLoad(JSON.stringify([what, version]), async (signal) => ({ what, shown: await fetch(signal) }));
  if (!value) return problem && <p className="soft">{sentence(problem)}</p>;
  const { shown } = value;
  return (
    <>
      {shown.why !== "" && (
        <div className="said">
          <blockquote>“{shown.why}”</blockquote>
          <p className="soft small">Only this sentence is from the agent. Cakrawala found out the rest.</p>
        </div>
      )}
      {shown.trouble && <p className="tone-note lines-of-text">{shown.trouble}</p>}
      {isWhole(shown) && <Whole about={shown} proposing={proposing} state={state} />}
      {isOther
        ? <Again onLook={() => look(waiting)} />
        : <Answer key={id} shown={shown} proposing={proposing} isFresh={value.what === what} />}
    </>
  );
}

/** In the place of the answer, because whoever read the old one has not seen the new one. */
function Again({ onLook }: { onLook: () => void }) {
  const place = useRef<HTMLElement>(null);
  // The answer went away, perhaps with the keyboard.
  useEffect(() => {
    if (document.activeElement === document.body) toBody(place.current!);
  }, []);
  return (
    <section ref={place} className="box again" role="status">
      <p className="tone-note">Your agent changed this proposal since you looked at it.</p>
      <button
        type="button" className="plain"
        onClick={(event) => {
          const body = bodyOf(event.currentTarget);
          body?.focus({ preventScroll: true });
          body?.scrollTo({ top: 0 });
          onLook();
        }}
      >
        Look at it again
      </button>
    </section>
  );
}

const MINUTE = 60_000;

function Ago({ at }: { at: number }) {
  const [, again] = useState(0);
  useEffect(() => {
    const timer = setInterval(() => again((times) => times + 1), MINUTE);
    return () => clearInterval(timer);
  }, []);
  return agoOf(at);
}

const NAMES = { before: "Before", now: "With this" };

function Whole({ about, proposing, state }: { about: About; proposing: Proposing; state: State }) {
  const { name, steps, since, results, between, is_all, mistakes, reasons, rights, files = [], others = [], stay = [] } = about;
  const { of, rest } = filesOf(steps, files);
  const more = results.filter(hasMore);
  const stays = stayWords(stay);
  const coming = new Set(steps.filter(({ is, is_picked }) => is_picked && is !== "gone").map(({ name }) => name));
  return (
    <>
      {since.map(({ text, is_notice }) => <p key={text} className={is_notice ? "tone-note" : "soft"}>{text}</p>)}
      <div className="facts">
        <Box title="Weight"><Weights before={about.before} now={about.now} /></Box>
        <Box title="Results">
          {results.map((one) => <p key={nameOf(one)}><Result one={one} /></p>)}
          {between.length > 0 && <p className="tone-note"><Named text={`Not compared, because other steps go on from ${between.length === 1 ? "it" : "them"}: ${between.map(coded).join(", ")}`} /></p>}
          {results.length + between.length === 0 && <p className="soft">None changes.</p>}
          {!is_all && results.length > 0 && <p className="soft small">This is with all steps. With fewer, it can be different.</p>}
        </Box>
        <Box title="New rights"><NewRights about={about} /></Box>
      </div>
      {rights && (
        <Box title="What it would do newly">
          <div className="wants">
            <WantRows rows={rights.rows} />
            {rights.rest.map((line, i) => <p key={i}><Pieces pieces={line} /></p>)}
          </div>
        </Box>
      )}
      {steps.map((step) => (
        <Step key={step.name} step={step} files={of.get(step.name) ?? []} onTick={() => proposing.tick(name, step.name)}>
          {step.view && <Sides {...step.view} state={state} coming={coming} />}
        </Step>
      ))}
      {steps.some(({ name }) => kindOf(name).kind !== "step") && (
        <p className="soft">A view and a story run nothing, so they add no weight and no rights. Without the tick, they stay as they are.</p>
      )}
      {rest.map((file) => <Box key={file.file} title={<FileName file={file} />}><Changed file={file} /></Box>)}
      {more.length > 0 && (
        <div className="came">
          {more.map((one) => (
            <Box key={nameOf(one)} title={<>How <span className="code">{nameOf(one)}</span> differs</>}>
              <Different other={one} names={NAMES} />
            </Box>
          ))}
        </div>
      )}
      {others.map(({ step, file }) => (
        <p key={`${step} ${file}`} className="tone-note"><Named text={`Your step ${coded(step)} uses ${coded(file)} too, so this changes it.`} /></p>
      ))}
      {stays && <p className="tone-note"><Named text={stays} /></p>}
      {reasons.map((reason) => <p key={reason} className="tone-note lines-of-text">{reason}</p>)}
      {mistakes.map(({ step, why }) => (
        <p key={step} className="tone-note lines-of-text">
          {is_all ? "With your own changes" : "With only these steps"}, <span className="code">{step}</span> would not work: {why}
        </p>
      ))}
    </>
  );
}

function Weights({ before, now }: { before: Weight; now: Weight }) {
  const work = workWords(before, now);
  // Only if it differs, because most changes leave it as it is.
  const hasGrowth = before.growth !== now.growth;
  const grade = ({ grade, at_least, growth }: Weight, isFirst: boolean) => {
    const words = grade === null ? "not known yet" : at_least ? `at least ${grade}` : grade;
    return (
      <>
        <span className={`tone-${grade ?? "note"}`}>{isFirst ? large(words) : words}</span>
        {hasGrowth && <> <Tag>{growth ?? "growth unknown"}</Tag></>}
      </>
    );
  };
  return (
    <>
      <p>{grade(before, true)} before, {grade(now, false)} after</p>
      {work && <p className="soft">{work}{now.mostly && <>, mostly <span className="code">{now.mostly}</span></>}</p>}
    </>
  );
}

function Result({ one }: { one: ResultOf }) {
  const words = resultWords(one);
  const tone = one.tone === "note" ? "tone-note" : one.tone === "soft" ? "soft" : undefined;
  return <span className={tone}><span className="code">{nameOf(one)}</span>{words.startsWith(":") ? "" : " "}{words}</span>;
}

function NewRights({ about: { rights, steps, code } }: { about: About }) {
  if (rights === undefined) return <p className="soft">{noRightsWords(steps)}</p>;
  // Without anything that holds a program back, its code can do more than what stands here.
  const isFree = code?.notice != null;
  return (
    <>
      {rights !== null ? (
        <>
          <p className="tone-note">{count(rights.rows.length, "new thing")} that it would do on your computer</p>
          <p className="soft">Cakrawala asks you before it does that.</p>
        </>
      ) : isFree ? <p>No new program</p> : (
        <>
          <p>None</p>
          <p className="soft">It starts no new program and reads no new file.</p>
        </>
      )}
      {code && <p className={isFree ? "tone-note" : "soft"}><Named text={codeWords(code.steps)} /></p>}
      {code?.notice && <p className="tone-note">{code.notice}</p>}
    </>
  );
}

type StepProps = { step: StepOf; files: FileOf[]; onTick: () => void; children: ReactNode };

/** A view shows its cards, and its lines only if somebody wants to see them. */
function Step({ step, files, onTick, children }: StepProps) {
  const { name, is_picked, is_free, needed_by, view } = step;
  const { kind, title } = kindOf(name);
  const along = alongWords(step);
  const changed = files.map((file) => (
    <div key={file.file} className="file">
      {files.length > 1 && <p className="soft small"><FileName file={file} /></p>}
      <Changed file={file} />
    </div>
  ));
  return (
    <section className="box" aria-label={kind === "step" ? name : `The ${kind} ${title}`} data-off={!is_picked || undefined}>
      <label className="tick">
        <input type="checkbox" checked={is_picked} disabled={!is_free || (is_picked && needed_by.length > 0)} onChange={onTick} />
        <b className="code">{title}</b>
        <span className="soft"><Named text={stepWords(step)} /></span>
        {!is_free && <span className="tone-note">cannot be taken</span>}
      </label>
      {along && <p className="soft"><Named text={along} /></p>}
      {changesOf(step).map((words) => <p key={words} className="soft"><Named text={words} /></p>)}
      {children}
      {view && changed.length > 0 ? <details><summary>Lines of <span className="code">{name}</span></summary>{changed}</details> : changed}
    </section>
  );
}

type SidesProps = { before: View | null; now: View; state: State; coming: ReadonlySet<string> };

/** The cards of a view that differ, as they are and as they would be. */
function Sides({ before, now, state, coming }: SidesProps) {
  const pairs = differing(before?.cards ?? [], now.cards);
  const titleOf = ({ title, name }: View) => title ?? name;
  const isRenamed = before !== null && titleOf(before) !== titleOf(now);
  const showsChanged = pairs.some(({ now }) => now !== null && usedBy(now).some((name) => coming.has(stepOf(name))));
  const card = (one: Card | null) =>
    one === null ? <p className="soft">No such card.</p>
      : one.mistake ? <Wrong {...one.mistake} />
      : <ViewCard shows={one} state={state} coming={coming} />;
  return (
    <div className="views">
      {isRenamed && <p className="soft">The title was “{titleOf(before)}” and is now “{titleOf(now)}”.</p>}
      {before?.mistake && <Wrong {...before.mistake} />}
      {!isRenamed && before && !before.mistake && pairs.length === 0 && (
        <p className="soft">It has the same cards. Only their order or something else in the file is different.</p>
      )}
      {pairs.map((pair, i) => (
        <div key={i} className="sides">
          {before && (
            <section aria-label="Before">
              <h4>Before</h4>
              {card(pair.before)}
            </section>
          )}
          <section aria-label="With this">
            <h4>With this</h4>
            {card(pair.now)}
          </section>
        </div>
      ))}
      {showsChanged && <p className="soft small">The cards show the results that you have now. They change with the next run.</p>}
    </div>
  );
}

const FileName = ({ file: { file, is_new } }: { file: FileOf }) => (
  <><span className="code">{file}</span>{is_new && <span className="soft"> is new</span>}</>
);

const Changed = ({ file: { lines, notes } }: { file: FileOf }) => (
  <>
    {notes.map((note) => <p key={note} className="tone-note">{note}</p>)}
    {lines && lines.length > 0 && <Lines lines={lines} />}
  </>
);

const bodyOf = (from: Element) => from.closest<HTMLElement>("[role=tabpanel]");

/** Goes to the body of the tab before a button with the focus goes away. */
const toBody = (from: Element) => bodyOf(from)?.focus({ preventScroll: true });

function Answer({ shown, proposing, isFresh }: { shown: Shown; proposing: Proposing; isFresh: boolean }) {
  const { take, refuse, isSending, why: reason } = proposing;
  const setReason = (why: string | null) => proposing.setWhy(shown.name, why);
  // Neither the first click nor a second one answers what nobody has read.
  const isReady = useReady(JSON.stringify([shown.proposal, shown.id, reason === null]));
  const isOff = isSending || !isReady || !isFresh;
  const picked = isWhole(shown) ? shown.steps.filter(({ is_picked }) => is_picked).map(({ name }) => name) : [];
  if (reason !== null) {
    return (
      <form
        className="box refusal"
        aria-label={`Refuse ${shown.name}`}
        onKeyDown={(event) => {
          if (event.key !== "Escape") return;
          toBody(event.currentTarget);
          setReason(null);
        }}
        onSubmit={(event) => {
          event.preventDefault();
          if (isOff) return;
          toBody(event.currentTarget);
          void refuse(shown, reason);
        }}
      >
        <h3>Refuse <span className="code">{shown.name}</span> for good?</h3>
        <input
          className="field" aria-label="Why? You can leave this empty." placeholder="Why? You can leave this empty."
          value={reason} maxLength={LONGEST} autoFocus autoComplete="off" onChange={(event) => setReason(event.target.value)}
        />
        <p className="soft small">Your agent reads the reason, and cannot propose the same again.</p>
        <div className="buttons">
          <button type="submit" className="plain tone-extreme" disabled={isOff}>Refuse it</button>
          <button type="button" className="link" onClick={(event) => { toBody(event.currentTarget); setReason(null); }}>Cancel</button>
        </div>
      </form>
    );
  }
  return (
    <div className="buttons answer">
      {isWhole(shown) && (
        <button
          type="button" className="go" disabled={isOff || shown.id === null}
          onClick={(event) => {
            toBody(event.currentTarget);
            void take(shown);
          }}
        >
          {picked.length === 0 ? "Take it" : `Take ${counted(picked)}`}
        </button>
      )}
      <button type="button" className="plain" disabled={isOff} onClick={() => setReason("")}>Refuse…</button>
      {isWhole(shown) && <span className="soft">Your versions from before are kept.</span>}
    </div>
  );
}

/** As in `crates/engine/src/proposal/refusal.rs`. */
const LONGEST = 500;

function Answered({ done, onClose }: { done: Done; onClose: () => void }) {
  const place = useRef<HTMLElement>(null);
  useEffect(() => { place.current!.scrollIntoView({ block: "nearest" }); }, [done]);
  const isTaken = done.is === "taken";
  return (
    <section ref={place} className="box" role="status">
      {isTaken ? <h3><span className="tone-light">✓</span> Taken from <span className="code">{done.name}</span></h3>
        : <h3><span className="code">{done.name}</span> is refused</h3>}
      {isTaken && <WayBack words={takenWords(done)} command={done.before?.command} />}
      {done.earlier.map((one, i) => <WayBack key={i} words={earlierWords(one, !isTaken)} command={one.command} />)}
      {isTaken && done.is_other && <p className="tone-note">Your agent has proposed something else under this name in the meantime.</p>}
      <div><button type="button" className="link" onClick={onClose}>Close</button></div>
    </section>
  );
}

const WayBack = ({ words, command }: { words: string[]; command: string | null | undefined }) => (
  <>
    {words.map((line) => <p key={line}><Named text={line} /></p>)}
    {command && <pre className="lines command">{command}</pre>}
  </>
);
