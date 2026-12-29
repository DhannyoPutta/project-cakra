// The code of a step, to read and to change. It is saved a moment after the last key.

import "./code.css";
import { useServer } from "../at.ts";
import { useLoad } from "../load.ts";
import { useEffect, useMemo, useReducer, useRef, type ReactNode } from "../react.ts";
import { Refusal, type Read, type Server } from "../server.ts";
import { Note, sentence } from "../panel/Panel.tsx";
import { Button } from "../parts/Button.tsx";
import { Message } from "../parts/Message.tsx";
import { edit as editor, showCode, type Editor } from "./codemirror.ts";
import { differing, Edit, type Standing } from "./edits.ts";

export type Edits = ReturnType<typeof useEdits>;

/** What was typed about each step of a project. It stays while the panel shows something else. */
export function useEdits(server: Server, what: "code" | "story") {
  const all = useRef(new Map<string, Edit>());
  useEffect(() => {
    const warn = (event: BeforeUnloadEvent) => {
      if (![...all.current.values()].some((edit) => edit.isUnsaved)) return;
      // The browser asks whether to leave. Until the answer, it is mostly saved.
      event.preventDefault();
      for (const edit of all.current.values()) void edit.flush();
    };
    window.addEventListener("beforeunload", warn);
    return () => window.removeEventListener("beforeunload", warn);
  }, []);
  return useMemo(
    () => ({
      what,
      of(step: string): Edit {
        let edit = all.current.get(step);
        if (!edit) {
          edit = new Edit({
            save: (text) => (what === "code" ? server.saveCode(step, text) : server.saveStory(step, text)),
            isAnswer: (error) => error instanceof Refusal,
          });
          all.current.set(step, edit);
        }
        return edit;
      },
      /** The step has another name now, or it is gone. */
      forget(step: string): void {
        all.current.delete(step);
      },
      /** Saves everything. Gives the steps for which that is not possible now. */
      async flush(): Promise<string[]> {
        const done = [...all.current].map(async ([step, edit]) => ((await edit.flush()) ? [] : [step]));
        return (await Promise.all(done)).flat();
      },
      /** The steps whose file has something else now, so that the user has to decide. */
      undecided(): [string, Edit][] {
        return [...all.current].filter(([, { standing }]) => standing.is === "changed");
      },
    }),
    [server],
  );
}

/** Saves everything that the steps have, which `isOne` are. Gives why that is not possible, or
 * nothing. */
export async function saveAll(all: Edits[], isOne: (step: string) => boolean): Promise<string | null> {
  const open = await Promise.all(all.map(async (edits) => ({ what: edits.what, steps: (await edits.flush()).filter(isOne) })));
  const first = open.find(({ steps }) => steps.length > 0);
  if (!first) return null;
  const { what, steps } = first;
  return `The ${what} of ${steps.join(", ")} is not saved yet. Its ${what === "code" ? "Code" : "Story"} tab says why.`;
}

/** Follows what happens to the code of a step. */
export function useEdit(edits: Edits, step: string): Edit {
  const [, again] = useReducer((times: number) => times + 1, 0);
  const edit = edits.of(step);
  useEffect(() => edit.listen(again), [edit]);
  return edit;
}

type Props = {
  step: string;
  edits: Edits;
  /** Changes whenever the file can have changed. */
  version: string;
};

export function Code({ step, edits, version }: Props) {
  const { read } = useServer();
  const edit = useEdit(edits, step);
  const { value, problem } = useLoad(`code ${step} ${version}`, async (signal) => {
    const take = edit.reading();
    const code = await read<Read>(step, "code", {}, signal);
    take(code);
    return code;
  });
  // What was typed stays also when the file cannot be read any more.
  const isHere = edit.isUnsaved || (value !== null && value.version !== null && edit.last !== null);
  const code = isHere ? edit.last : value;
  if (!code) return problem === null ? null : <Note>{sentence(problem)}</Note>;
  const { run, text, why } = code;
  const file = code.file ?? step;
  const { standing } = edit;
  return (
    <div className="code-of-step">
      {run !== null && <pre className="run">{run}</pre>}
      {code.file && !(isHere && standing.is === "changed") && <p className="soft small code">{file}</p>}
      {isHere ? (
        <>
          <Trouble standing={standing} />
          {standing.is === "changed"
            ? <Choice edit={edit} file={file} theirs={standing.theirs.text} />
            : <><Kept edit={edit} /><Write key={file} edit={edit} file={file} /></>}
        </>
      ) : (
        <>
          {why && <Note>{sentence(why)}</Note>}
          {text !== null && <pre>{text}</pre>}
        </>
      )}
    </div>
  );
}

export function Trouble({ standing }: { standing: Standing }) {
  const why = standing.is === "trouble" || standing.is === "changed" ? standing.why : null;
  if (!why) return null;
  return (
    <Message is="note" role="alert">Not saved. {sentence(why)}</Message>
  );
}

/** After the user chose a version. */
export function Kept({ edit }: { edit: Edit }) {
  if (!edit.kept) return null;
  return (
    <Message is="news" acts={<Button isLow onClick={() => void edit.takeOther()}>Take the other one instead</Button>}>
      Kept the version from the {edit.kept.which === "mine" ? "board" : "file"}.
    </Message>
  );
}

function Write({ edit, file }: { edit: Edit; file: string }) {
  const place = useRef<HTMLDivElement>(null);
  const shown = useRef<Editor | null>(null);
  useEffect(() => {
    const one = editor(place.current!, {
      file,
      text: edit.text,
      memory: edit.memory,
      type: (text) => edit.type(text),
      save: () => void edit.flush(),
    });
    shown.current = one;
    return () => {
      edit.memory = one.end();
      shown.current = null;
      void edit.flush();
    };
  }, [edit, file]);
  // Nothing happens if this is what was typed.
  useEffect(() => shown.current?.set(edit.text));
  return <div ref={place} className="editor" />;
}

/** The file was changed in two places. */
export function Choice({ edit, file, theirs }: { edit: Edit; file: string; theirs: string }) {
  const mine = edit.text;
  const [onlyMine, onlyTheirs] = useMemo(() => differing(mine, theirs), [mine, theirs]);
  const version = (title: string, text: string, marked: ReadonlySet<number>, button: ReactNode) => (
    <section>
      <p className="soft">{title}</p>
      <Shown file={file} text={text} marked={marked} />
      {button}
    </section>
  );
  const keep = (which: "mine" | "theirs", kind: "main" | "plain") => (
    <Button kind={kind} onClick={() => void edit.keep(which)}>Keep this one</Button>
  );
  return (
    <div className="choice">
      <Message is="note" role="alert">
        <span className="code">{file}</span> was also changed outside of the board. Which one should stay?
      </Message>
      <div className="both">
        {version("Here on the board", mine, onlyMine, keep("mine", "main"))}
        {version("In the file", theirs, onlyTheirs, keep("theirs", "plain"))}
      </div>
      <p className="soft">You can still take the other one afterwards.</p>
    </div>
  );
}

function Shown({ file, text, marked }: { file: string; text: string; marked: ReadonlySet<number> }) {
  const place = useRef<HTMLDivElement>(null);
  useEffect(() => showCode(place.current!, file, text, marked), [file, text, marked]);
  return <div ref={place} className="version" />;
}

/** In a word, for the row on top. */
export function Saved({ edits, step }: { edits: Edits; step: string }) {
  const { last, standing } = useEdit(edits, step);
  if (!last) return null;
  switch (standing.is) {
    case "saved":
      return <span>Saved</span>;
    case "saving":
      return <span>Saving…</span>;
    default:
      return <span className="tone-note">Not saved</span>;
  }
}
