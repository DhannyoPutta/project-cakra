// The scratchpad: a few lines of SQL or Python that somebody tries on the results of the
// project. No card, no file and no result changes, until one of them becomes a step.

import "./scratch.css";
import { useServer } from "../at.ts";
import { Name } from "../canvas/NewCard.tsx";
import { edit as editor, type Editor } from "../code/codemirror.ts";
import { useFile } from "../load.ts";
import { Named } from "../Named.tsx";
import { Note, sentence } from "../panel/Panel.tsx";
import { codeFor } from "../panel/setup.ts";
import { Grid, type Rows } from "../panel/Table.tsx";
import { Button, Buttons } from "../parts/Button.tsx";
import { OneOf } from "../parts/Choice.tsx";
import { Message } from "../parts/Message.tsx";
import { useEffect, useReducer, useRef, useState } from "../react.ts";
import type { State } from "../state.ts";
import { footOf, needsClick, readsOf, weightOf, wrongOf, type Language, type Ran, type Try, type Typed } from "./tries.ts";
import type { Tries } from "./useTries.ts";

const LANGUAGES: [Language, string][] = [["sql", "SQL"], ["python", "Python"]];

type Props = {
  state: Pick<State, "tries" | "light" | "question" | "folder">;
  tries: Tries;
  /** After one became a step with this name. */
  onStep: (name: string) => void;
};

export function Scratchpad({ state, tries, onStep }: Props) {
  const { tries: all, light, question, folder } = state;
  if (all.length === 0 && question) {
    return <Note>You can try SQL and Python here once this project is allowed. The board asks for that when you click Run.</Note>;
  }
  return (
    <div className="tries">
      {all.length === 0 && (
        <p className="soft">Try a few lines on any result of the project. No card, no file and no result changes.</p>
      )}
      {all.map((one) => (
        <One
          key={one.id}
          one={one}
          tries={tries}
          runsLight={light.is_on && light.trouble === null}
          folder={folder}
          onStep={onStep}
        />
      ))}
      <Button kind="text" isOff={tries.isSending} onClick={() => void tries.add(all.at(-1)?.language ?? "sql")}>
        {all.length === 0 ? "+ New try" : "+ Another try"}
      </Button>
    </div>
  );
}

type OneProps = { one: Try; tries: Tries; runsLight: boolean; folder: string; onStep: (name: string) => void };

function One({ one, tries, runsLight, folder, onStep }: OneProps) {
  const { id, ran, mistake } = one;
  const typed = tries.of(one);
  const [, again] = useReducer((times: number) => times + 1, 0);
  useEffect(() => typed.listen(again), [typed]);
  typed.meet(one);
  const [open, setOpen] = useState<"step" | "delete" | null>(null);
  const place = useRef<HTMLElement>(null);
  const isMeant = typed.isMeant(one);
  // What stands there now, with what is known of the text before until there is more.
  const now: Try = { ...one, text: typed.text, language: typed.language };
  const isEmpty = now.text.trim() === "";
  const weight = weightOf(now);
  const run = () => {
    if (!isEmpty) void tries.run(id);
  };
  const isOld = !isMeant || !ran?.is_current;
  return (
    <section ref={place} className="try" aria-label={`Try ${id}`} data-try={id}>
      <div className="line">
        <OneOf words="Written in" isLow all={LANGUAGES} value={now.language} onPick={(language) => {
          tries.forgetWish(id);
          typed.speak(language);
        }} />
        <span className="acts small">
          <span className="soft" title={one.unknown?.why}>
            {weight && <><span className={`tone-${weight.tone}`}>{weight.word}</span>{weight.rest}</>}
          </span>
          {one.seconds !== null && <Going since={one.seconds} />}
          {one.is_running
            ? <Button isLow onClick={() => void tries.stop(id)}>Stop</Button>
            : needsClick({ ...now, is_known: isMeant }, runsLight) && (
              <Button kind="main" isLow isOff={tries.isSending} onClick={run}>Run</Button>
            )}
        </span>
      </div>
      <Write key={now.language} typed={typed} id={id} isNew={tries.newest === id} onFocus={tries.met} run={run} type={(text) => {
        tries.forgetWish(id);
        typed.type(text);
      }} />
      {typed.trouble && <Message is="note" role="alert">Not saved. {sentence(typed.trouble)}</Message>}
      {mistake && !isEmpty && <pre className="tone-extreme">{wrongOf(mistake)}</pre>}
      {ran && !isEmpty && <Gave id={id} ran={ran} isOld={isOld} />}
      <div className="line">
        {open === null && (
          <>
            <span className="soft small"><Named text={footOf(now, isMeant)} /></span>
            <span className="acts small">
              {!isEmpty && <Button isLow onClick={() => setOpen("step")}>Make it a step</Button>}
              <Button isLow kind="text" onClick={() => (isEmpty ? void tries.remove(id) : setOpen("delete"))}>Delete</Button>
            </span>
          </>
        )}
        {open === "delete" && (
          <>
            <span>Delete this try? Nobody can bring it back.</span>
            <span className="acts small">
              <Button isLow kind="main" isFirst onClick={() => void tries.remove(id)}>Delete</Button>
              <Button isLow onClick={() => setOpen(null)}>Keep it</Button>
            </span>
          </>
        )}
        {open === "step" && (
          <MakeStep
            one={now}
            // Only then is it clear what it gives.
            isReady={now.language === "sql" || (!isOld && ran?.mistake === null)}
            folder={folder}
            make={async (name) => {
              const why = await tries.makeStep(id, name);
              if (why === null) onStep(name);
              return why;
            }}
            onClose={() => {
              setOpen(null);
              place.current!.querySelector<HTMLElement>(".cm-content")?.focus();
            }}
          />
        )}
      </div>
    </section>
  );
}

/** After so many seconds, one wants to know that something goes on. */
const LONG = 1;

function Going({ since }: { since: number }) {
  const start = useRef(performance.now() - since * 1000);
  const [, again] = useReducer((times: number) => times + 1, 0);
  useEffect(() => {
    const clock = setInterval(again, 1000);
    return () => clearInterval(clock);
  }, []);
  const seconds = Math.floor((performance.now() - start.current) / 1000);
  return seconds < LONG ? null : <span className="tone-medium">{`Running, ${seconds} s`}</span>;
}

type WriteProps = { typed: Typed; id: number; isNew: boolean; onFocus: () => void; type: (text: string) => void; run: () => void };

function Write({ typed, id, isNew, onFocus, type, run }: WriteProps) {
  const place = useRef<HTMLDivElement>(null);
  const shown = useRef<Editor | null>(null);
  // The editor keeps the hands that it got at first.
  const hands = useRef({ type, run });
  hands.current = { type, run };
  useEffect(() => {
    const one = editor(place.current!, {
      file: `Try ${id}.${typed.language === "sql" ? "sql" : "py"}`,
      text: typed.text,
      memory: typed.memory,
      type: (text) => hands.current.type(text),
      save: () => void typed.flush(),
      run: () => hands.current.run(),
    });
    shown.current = one;
    return () => {
      typed.memory = one.end();
      shown.current = null;
      void typed.flush();
    };
  }, [typed]);
  // It can be there before the answer to the click that made it.
  useEffect(() => {
    if (!isNew) return;
    shown.current!.focus();
    place.current!.closest(".try")!.scrollIntoView({ block: "nearest" });
    onFocus();
  }, [isNew]);
  // Nothing happens if this is what was typed.
  useEffect(() => shown.current?.set(typed.text));
  return <div ref={place} className="typed" />;
}

type GaveProps = { id: number; ran: Ran; isOld: boolean };

/** What it printed, and what its last line was. */
function Gave({ id, ran, isOld }: GaveProps) {
  const { printed, text, mistake, has_rows, pictures } = ran;
  if (!(printed || text || mistake || has_rows || pictures)) return null;
  return (
    <div className="gave" data-old={isOld || undefined}>
      {printed && <pre>{printed.trimEnd()}</pre>}
      {text !== null && <pre>{text}</pre>}
      {has_rows && <Few id={id} ran={ran} />}
      {Array.from({ length: pictures }, (_, i) => <Picture key={i} id={id} ran={ran} number={i + 1} />)}
      {mistake && <pre className="tone-extreme">{wrongOf(mistake)}</pre>}
    </div>
  );
}

/** So many rows show at first, and so many more with each click. */
const FIRST = 10;
const MORE = 100;

function Few({ id, ran }: { id: number; ran: Ran }) {
  const { readTried } = useServer();
  const [table, setTable] = useState<Rows | null>(null);
  const [problem, setProblem] = useState<string | null>(null);
  const isGone = useRef(new AbortController());
  const read = (from: number, most: number) => {
    const { signal } = isGone.current;
    readTried(id, { from, most }, signal).then(
      (next) => {
        if (signal.aborted) return;
        setProblem(null);
        setTable((table) => (table && from > 0 ? { ...next, rows: [...table.rows, ...next.rows] } : next));
      },
      (error) => signal.aborted || setProblem(error.message),
    );
  };
  useEffect(() => {
    isGone.current = new AbortController();
    read(0, FIRST);
    return () => isGone.current.abort();
  }, [ran.id]);
  if (problem) return <Note>{sentence(problem)}</Note>;
  if (!table) return null;
  const left = ran.rows === null ? null : ran.rows - table.rows.length;
  return (
    <>
      <Grid table={table} />
      {table.has_more && (
        <Button isLow kind="text" onClick={() => read(table.rows.length, MORE)}>
          {left === null ? "More rows" : `${left.toLocaleString("en")} more ${left === 1 ? "row" : "rows"}`}
        </Button>
      )}
    </>
  );
}

function Picture({ id, ran, number }: { id: number; ran: Ran; number: number }) {
  const { fetchTried } = useServer();
  const { address, problem } = useFile(`${id} ${ran.id} ${number}`, (signal) => fetchTried(id, number, signal));
  if (problem) return <Note>{sentence(problem)}</Note>;
  return address && <img className="picture" src={address} alt={`Picture ${number} of try ${id}`} />;
}

type MakeProps = {
  one: Try;
  isReady: boolean;
  folder: string;
  make: (name: string) => Promise<string | null>;
  onClose: () => void;
};

function MakeStep({ one, isReady, folder, make, onClose }: MakeProps) {
  const [name, setName] = useState("");
  const [why, setWhy] = useState<string | null>(null);
  const [isSending, setSending] = useState(false);
  if (!isReady) {
    return (
      <>
        <span>Run it once first, so that it is clear what the step gives.</span>
        <Button isLow isFirst onClick={onClose}>Close</Button>
      </>
    );
  }
  const reads = readsOf(one).replace(/^Reads/, "Gets");
  return (
    <form
      className="make"
      onKeyDown={(event) => event.key === "Escape" && onClose()}
      onSubmit={(event) => {
        event.preventDefault();
        if (name === "" || isSending) return;
        setSending(true);
        void make(name).then((why) => {
          setWhy(why);
          setSending(false);
        });
      }}
    >
      <span>Name</span>
      <Name value={name} onType={setName} isFirst />
      <Buttons>
        <Button kind="main" isSend isOff={name === "" || isSending}>Add step</Button>
        <Button onClick={onClose}>Cancel</Button>
      </Buttons>
      <span className="soft small">
        <Named text={`${reads}Its code goes into \`${codeFor(name, one.language, folder)}\`.`} />
      </span>
      {why && <Message is="note" role="alert"><Named text={sentence(why)} /></Message>}
    </form>
  );
}
