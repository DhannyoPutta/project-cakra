// The story of a step, for whoever wants to explain it. One writes it as in any other editor
// and sees at once what it looks like. Values and charts in it show the newest results, and
// nothing ever runs because of it.

import "./story.css";
import { useServer } from "../at.ts";
import { Choice, Kept, Trouble, useEdit, type Edits } from "../code/Code.tsx";
import { drawText, type Drawn } from "../code/codemirror.ts";
import type { Edit as Typed } from "../code/edits.ts";
import { useLoad } from "../load.ts";
import { Note, sentence } from "../panel/Panel.tsx";
import { useEffect, useLayoutEffect, useMemo, useRef, useState, type Clicked } from "../react.ts";
import type { Read } from "../server.ts";
import type { State } from "../state.ts";
import { CardForm, type Form } from "../views/CardForm.tsx";
import { EMPTY, finished, showsOf, type Shows } from "../views/views.ts";
import { draw, isForTheBrowser, type Inset } from "./draw.ts";
import { Insets, type Acting } from "./Insets.tsx";
import { read as piecesOf, type Piece } from "./read.ts";
import { Tools } from "./Tools.tsx";
import * as write from "./write.ts";

const HINT = "What does this step do, and why? Write it here.";

type Props = { step: string; state: State; edits: Edits; version: string };

/** `version` is another one as soon as the file is. */
export function Story({ step, state, edits, version }: Props) {
  const { read } = useServer();
  const edit = useEdit(edits, step);
  const { value, problem } = useLoad(`story ${step} ${version}`, async (signal) => {
    const take = edit.reading();
    const story = await read<Read>(step, "story", {}, signal);
    take(story);
    return story;
  });
  // What was typed stays also when the file cannot be read any more.
  const isHere = edit.isUnsaved || (value !== null && edit.last !== null);
  if (!isHere) return problem === null ? null : <Note>{sentence(problem)}</Note>;
  const file = edit.last?.file ?? step;
  const { standing } = edit;
  return (
    <div className="code-of-step story">
      <Trouble standing={standing} />
      {standing.is === "changed"
        ? <Choice edit={edit} file={file} theirs={standing.theirs.text} />
        : <><Kept edit={edit} /><Writing step={step} state={state} edit={edit} /></>}
    </div>
  );
}

/** The story as it was in an earlier run. */
export function Told({ step, state }: { step: string; state: State }) {
  const { read } = useServer();
  const { value, problem } = useLoad(`story ${step}`, (signal) => read<Read>(step, "story", {}, signal));
  const place = useRef<HTMLDivElement>(null);
  const { shown, parts } = useDrawn(state);
  const text = value?.text ?? "";
  useLayoutEffect(() => {
    if (text === "") return;
    const drawn = drawText(place.current!, { ...shown.hands, label: `Story of ${step}`, text, memory: null, hint: "" });
    shown.current = drawn;
    return () => {
      shown.current = null;
      drawn.end();
    };
  }, [text]);
  if (problem) return <Note>{sentence(problem)}</Note>;
  if (!value) return null;
  if (text === "") return <Note>This step had no story in this run.</Note>;
  return (
    <div className="code-of-step story">
      <div ref={place} className="editor" onClick={openLink} />
      <Insets {...parts} state={state} acting={null} />
    </div>
  );
}

const NO_PLACES: ReadonlyMap<string, HTMLElement> = new Map();
const NO_INSETS: ReadonlyMap<string, Inset> = new Map();

/** What the editor asks for to draw a story, and what stands in it then. */
function useDrawn(state: State) {
  const [places, setPlaces] = useState(NO_PLACES);
  const [insets, setInsets] = useState(NO_INSETS);
  const names = (state.steps ?? []).map(({ name }) => name).join(" ");
  const latest = useRef(names);
  latest.current = names;
  const shown = useMemo(() => {
    let last: { text: string; pieces: Piece[] } = { text: "", pieces: [] };
    let before = "";
    return {
      current: null as Drawn | null,
      hands: {
        draw: (text: string, chosen: { from: number; to: number } | null) => {
          if (text !== last.text) last = { text, pieces: piecesOf(text) };
          const { marks, insets } = draw(last.pieces, chosen, (name) => latest.current.split(" ").includes(name));
          const now = JSON.stringify([...insets]);
          if (now !== before) setInsets(insets);
          before = now;
          return marks;
        },
        onPlaces: setPlaces,
      },
    };
  }, []);
  // Braces around the name of a new step are a value now.
  useEffect(() => shown.current?.drawAgain(), [names]);
  return { shown, parts: { places, insets } };
}

/** Another page never gets to know this one, and nothing but web pages opens. */
function openLink(event: Clicked) {
  if (!event.ctrlKey && !event.metaKey) return;
  const address = (event.target as Element).closest<HTMLElement>("[data-address]")?.dataset.address;
  if (address && isForTheBrowser(address)) window.open(address, "_blank", "noopener,noreferrer");
}

/** A card that somebody works on. `inset` is the one that it is instead of. */
type Draft = { shows: Shows; inset: Extract<Inset, { is: "card" }> | null };

function Writing({ step, state, edit }: { step: string; state: State; edit: Typed }) {
  const server = useServer();
  const place = useRef<HTMLDivElement>(null);
  const { shown, parts } = useDrawn(state);
  const [draft, setDraft] = useState<Draft | null>(null);
  const [isSending, setSending] = useState(false);
  const [said, say] = useState<{ words: string; isWrong: boolean } | null>(null);
  const fail = (error: unknown) => say({ words: sentence((error as Error).message), isWrong: true });

  const addPictures = async (files: File[]) => {
    const pictures = files.filter(({ type }) => type.startsWith("image/"));
    if (pictures.length === 0) return say({ words: "Only pictures can go into a story.", isWrong: true });
    say({ words: pictures.length === 1 ? "Saving the picture…" : "Saving the pictures…", isWrong: false });
    try {
      for (const picture of pictures) {
        const path = await server.savePicture(step, picture);
        shown.current?.change(write.picture(path));
      }
      say(null);
    } catch (error) {
      fail(error);
    }
  };
  const latest = useRef(addPictures);
  latest.current = addPictures;

  // Before the first picture, or the text would jump into its place.
  useLayoutEffect(() => {
    const drawn = drawText(place.current!, {
      ...shown.hands,
      label: `Story of ${step}`,
      text: edit.text,
      memory: edit.memory,
      hint: HINT,
      writing: {
        type: (text) => edit.type(text),
        save: () => void edit.flush(),
        keys: {
          "Mod-b": write.bold,
          "Mod-i": write.italic,
          "Mod-k": write.link,
          Enter: write.goOn,
          Tab: (text, chosen) => write.shift(text, chosen, 1),
          "Shift-Tab": (text, chosen) => write.shift(text, chosen, -1),
        },
        takeFiles: (files) => {
          void latest.current(files);
          return true;
        },
      },
    });
    shown.current = drawn;
    return () => {
      shown.current = null;
      edit.memory = drawn.end();
      void edit.flush();
    };
  }, [edit]);
  // Nothing happens if this is what was typed.
  useEffect(() => shown.current?.set(edit.text));
  useEffect(() => {
    if (!draft) shown.current?.measure();
  }, [draft]);

  const change = (how: Parameters<Drawn["change"]>[0]) => {
    say(null);
    shown.current?.change(how);
    shown.current?.focus();
  };
  /** Where a card is now. Somebody can have changed the text since then. */
  const placeOf = ({ from, text }: Extract<Inset, { is: "card" }>) => {
    const same = piecesOf(edit.text).filter((piece) => piece.is === "card" && piece.text === text);
    return same.sort((a, b) => Math.abs(a.from - from) - Math.abs(b.from - from))[0] ?? null;
  };
  const save = async (): Promise<string | null> => {
    if (!draft) return null;
    setSending(true);
    try {
      const text = await server.writeCard(draft.inset?.text ?? "", finished(draft.shows));
      const old = draft.inset && placeOf(draft.inset);
      if (draft.inset && !old) return "This chart changed in the meantime. Press Cancel to see what it is now.";
      setDraft(null);
      change(old ? () => write.changeCard(old, text) : write.card(text));
      return null;
    } catch (error) {
      return (error as Error).message;
    } finally {
      setSending(false);
    }
  };
  const form: Form | null = draft && {
    shows: draft.shows,
    isNew: draft.inset === null,
    isSending,
    write: (how) => setDraft((draft) => draft && { ...draft, shows: how(draft.shows) }),
    save,
    drop: () => {
      setDraft(null);
      shown.current?.focus();
    },
  };
  const acting: Acting = {
    onChange: (inset, card) => setDraft({ inset, shows: showsOf(card) }),
    onDelete: (inset) => {
      const old = placeOf(inset);
      if (old) change((text) => write.without(text, old));
    },
  };
  return (
    <>
      {form && <div className="story-form"><CardForm form={form} state={state} chosen={step} /></div>}
      <div className="writing" hidden={form !== null}>
        <Tools
          state={state}
          onChange={change}
          onChart={() => setDraft({ inset: null, shows: EMPTY })}
          onPictures={(files) => void addPictures(files)}
        />
        {said && <p className={said.isWrong ? "tone-note small" : "soft small"} role={said.isWrong ? "alert" : "status"}>{said.words}</p>}
        <div ref={place} className="editor" onClick={openLink} />
      </div>
      <Insets {...parts} state={state} acting={acting} />
    </>
  );
}
