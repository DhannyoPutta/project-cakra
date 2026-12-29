// Shows and changes code. The only file that knows CodeMirror, so that it can be replaced in
// one place, as with React (D34).

import { defaultKeymap, history, historyKeymap, indentWithTab } from "@codemirror/commands";
import { python } from "@codemirror/lang-python";
import { PostgreSQL, sql } from "@codemirror/lang-sql";
import { bracketMatching, HighlightStyle, indentOnInput, indentUnit, StreamLanguage, syntaxHighlighting } from "@codemirror/language";
import { powerShell } from "@codemirror/legacy-modes/mode/powershell";
import { r } from "@codemirror/legacy-modes/mode/r";
import { shell } from "@codemirror/legacy-modes/mode/shell";
import { EditorState, StateEffect, StateField, Transaction, type Extension, type Range as Placed } from "@codemirror/state";
import {
  Decoration, EditorView, highlightActiveLine, highlightSpecialChars, keymap, lineNumbers, placeholder, WidgetType,
  type DecorationSet,
} from "@codemirror/view";
import { tags } from "@lezer/highlight";
import { mirror } from "../mirror.ts";
import { theme, type Colours } from "../theme.ts";

const { fonts, gaps } = theme;
/** By their names, so that they change with the theme. */
const colour = (name: keyof Colours) => `var(--colours-${name})`;

const LANGUAGES: Record<string, () => Extension> = {
  sql: () => sql({ dialect: PostgreSQL }),
  py: () => [python(), indentUnit.of("    ")],
  sh: () => StreamLanguage.define(shell),
  bash: () => StreamLanguage.define(shell),
  zsh: () => StreamLanguage.define(shell),
  ps1: () => StreamLanguage.define(powerShell),
  r: () => StreamLanguage.define(r),
};

const languageOf = (file: string): Extension =>
  LANGUAGES[file.split(".").at(-1)!.toLowerCase()]?.() ?? [];

const words = HighlightStyle.define([
  { tag: [tags.keyword, tags.operatorKeyword, tags.modifier], color: colour("codeWord") },
  { tag: [tags.string, tags.special(tags.string)], color: colour("codeText") },
  { tag: [tags.number, tags.bool, tags.null], color: colour("codeNumber") },
  { tag: tags.comment, color: colour("soft"), fontStyle: "italic" },
]);

const look = EditorView.theme(
  {
    "&": { height: "100%", color: colour("text"), fontSize: fonts.point },
    "&.cm-focused": { outline: "none" },
    ".cm-scroller": { fontFamily: fonts.code, lineHeight: "1.6" },
    ".cm-content": { padding: `0 0 ${gaps.m}`, caretColor: colour("text") },
    ".cm-line": { padding: `0 ${gaps.l} 0 ${gaps.s}` },
    ".cm-gutters": { background: colour("panel"), border: "0", color: colour("lineNumber") },
    ".cm-lineNumbers .cm-gutterElement": { minWidth: "36px", padding: `0 ${gaps.xs} 0 ${gaps.l}` },
    ".cm-activeLine": { background: "none" },
    "&.cm-focused .cm-activeLine": { background: colour("card") },
    "&.cm-focused .cm-matchingBracket": { background: colour("edge") },
    "&.cm-focused .cm-nonmatchingBracket": { background: "none" },
    ".cm-differs": { background: colour("differs") },
    ".cm-specialChar": { color: colour("extreme") },
  },
  { dark: true },
);

/** What the engine does not take, because nobody would see that it is there. */
const UNSEEN = /[\u00a0\u115f\u1160\u1680\u180b-\u180e\u2000-\u200f\u202f\u205f-\u206f\u2800\u3000\u3164\ufe00-\ufe0f]/g;

const always = (file: string): Extension => [
  lineNumbers(),
  highlightSpecialChars({ addSpecialChars: UNSEEN }),
  syntaxHighlighting(words),
  languageOf(file),
  look,
];

let mirrored: unknown = null;

type Memory = { file: string; state: EditorState; top: number };

type Hands = {
  file: string;
  text: string;
  /** What `end` gave for the same step, or nothing. */
  memory: unknown;
  type: (text: string) => void;
  /** Whoever is used to it presses Ctrl-S. */
  save: () => void;
  /** Ctrl-Enter, where the lines can be run from here. */
  run?: () => void;
};

const isOurs = (change: Transaction) => change.annotation(Transaction.remote) === true;

/** The file changed from outside. What is the same stays, with the cursor. */
function replace(view: EditorView, text: string) {
  const now = view.state.doc.toString();
  if (now === text) return;
  let start = 0;
  while (start < now.length && start < text.length && now[start] === text[start]) start += 1;
  let [end, last] = [now.length, text.length];
  while (end > start && last > start && now[end - 1] === text[last - 1]) {
    end -= 1;
    last -= 1;
  }
  view.dispatch({
    changes: { from: start, to: end, insert: text.slice(start, last) },
    annotations: [Transaction.remote.of(true), Transaction.addToHistory.of(false)],
  });
}

export type Editor = ReturnType<typeof edit>;

export function edit(place: HTMLElement, { file, text, memory, type, save, run }: Hands) {
  mirrored ??= mirror(document.head);
  const extensions: Extension = [
    always(file),
    history(),
    indentOnInput(),
    bracketMatching(),
    highlightActiveLine(),
    EditorView.contentAttributes.of({ "aria-label": `${file}. Escape and then Tab leaves it` }),
    keymap.of([
      { key: "Mod-s", run: () => (save(), true) },
      ...(run ? [{ key: "Mod-Enter", run: () => (run(), true) }] : []),
      ...defaultKeymap,
      ...historyKeymap,
      indentWithTab,
    ]),
    EditorView.updateListener.of(({ docChanged, state, transactions }) => {
      if (docChanged && !transactions.every(isOurs)) type(state.doc.toString());
    }),
    EditorView.domEventHandlers({ blur: () => void save() }),
  ];
  const known = memory as Memory | null;
  const isSame = known?.file === file;
  // It still has the hands from then, which are the same ones for each step.
  const state = isSame ? known.state : EditorState.create({ doc: text, extensions });
  const view = new EditorView({ state, parent: place });
  const set = (text: string) => replace(view, text);
  set(text);
  if (isSame) view.scrollDOM.scrollTop = known.top;
  return {
    set,
    focus: () => view.focus(),
    /** Gives what brings back the cursor and Ctrl-Z. */
    end(): unknown {
      const memory: Memory = { file, state: view.state, top: view.scrollDOM.scrollTop };
      view.destroy();
      return memory;
    },
  };
}

/** Only to look at, with some lines marked, counted from 0. Gives what ends it. */
export function showCode(place: HTMLElement, file: string, text: string, marked: ReadonlySet<number>) {
  mirrored ??= mirror(document.head);
  const line = Decoration.line({ class: "cm-differs" });
  const start = EditorState.create({ doc: text });
  const marks = [...marked].sort((a, b) => a - b).map((at) => line.range(start.doc.line(at + 1).from));
  const view = new EditorView({
    parent: place,
    doc: text,
    extensions: [
      always(file),
      EditorView.lineWrapping,
      EditorState.readOnly.of(true),
      EditorView.editable.of(false),
      EditorView.decorations.of(Decoration.set(marks)),
    ],
  });
  return () => view.destroy();
}

type Place = { from: number; to: number };

/** How a text with a look differs from its letters. `look` is the name of a style. */
export type Mark =
  | (Place & { is: "hidden" })
  | (Place & { is: "words"; look: string; about?: string; address?: string })
  | (Place & { is: "sign"; sign: string })
  /** One line, by its first letter, or all lines of a part. */
  | { is: "line"; from: number; look: string }
  | (Place & { is: "lines"; look: string })
  /** Here stands something that the page shows itself, by its key. The arrow keys go into a
   * block, unless they pass it. */
  | (Place & { is: "inset"; key: string; isBlock: boolean; isPassed: boolean });

/** One change, and what is chosen after it. */
export type OneChange = Place & { insert: string; chosen: Place };

type Drawer = {
  /** Says what it is for programs that read the screen. */
  label: string;
  text: string;
  /** What `end` gave for the same text, or nothing. */
  memory: unknown;
  /** While nothing is written yet. */
  hint: string;
  /** `chosen` is nothing while nobody works in it. */
  draw: (text: string, chosen: Place | null) => readonly Mark[];
  /** Where the page can show its own parts now. */
  onPlaces: (places: ReadonlyMap<string, HTMLElement>) => void;
  /** Without these, the text can only be read. */
  writing?: {
    type: (text: string) => void;
    save: () => void;
    /** By key, such as `Mod-b`. What gives nothing leaves the key to others. */
    keys: Record<string, (text: string, chosen: Place) => OneChange | null>;
    /** Somebody pasted files, or let them go over the text. Gives whether they are used. */
    takeFiles: (files: File[]) => boolean;
  };
};

export type Drawn = ReturnType<typeof drawText>;

/** A text for people. It looks as it will be, also while somebody writes it. */
export function drawText(place: HTMLElement, { label, text, memory, hint, draw, onPlaces, writing }: Drawer) {
  mirrored ??= mirror(document.head);
  const places = new Map<string, HTMLElement>();
  const again = StateEffect.define<{ hasFocus: boolean } | null>();
  let isOver = false;
  let isTold = true;
  const tell = () => {
    if (!isTold) return;
    isTold = false;
    // Not in the middle of what CodeMirror does.
    queueMicrotask(() => {
      isTold = true;
      if (!isOver) onPlaces(new Map(places));
    });
  };
  const sizes = new ResizeObserver(() => view.requestMeasure());

  class Inset extends WidgetType {
    readonly key: string;
    readonly isBlock: boolean;
    constructor(key: string, isBlock: boolean) {
      super();
      this.key = key;
      this.isBlock = isBlock;
    }
    override eq(other: Inset) {
      return other.key === this.key && other.isBlock === this.isBlock;
    }
    toDOM() {
      const element = document.createElement(this.isBlock ? "div" : "span");
      element.className = this.isBlock ? "inset block" : "inset";
      places.set(this.key, element);
      if (this.isBlock) sizes.observe(element);
      tell();
      return element;
    }
    override destroy(element: HTMLElement) {
      sizes.unobserve(element);
      if (places.get(this.key) !== element) return;
      places.delete(this.key);
      tell();
    }
    // What stands in a block has buttons of its own. A click on a word is one on the text,
    // and so is one on what says so.
    override ignoreEvent({ target }: Event) {
      return this.isBlock && !(target as Element).closest?.("button, [data-text]")?.matches("[data-text]");
    }
  }

  class Sign extends WidgetType {
    readonly sign: string;
    constructor(sign: string) {
      super();
      this.sign = sign;
    }
    override eq(other: Sign) {
      return other.sign === this.sign;
    }
    toDOM() {
      const element = document.createElement("span");
      element.className = "sign-of-item";
      element.textContent = this.sign;
      return element;
    }
  }

  type Shown = { hasFocus: boolean; set: DecorationSet; blocks: Place[] };
  const show = (state: EditorState, hasFocus: boolean): Shown => {
    const { from, to } = state.selection.main;
    const all: Placed<Decoration>[] = [];
    const blocks: Place[] = [];
    for (const mark of draw(state.doc.toString(), hasFocus ? { from, to } : null)) {
      switch (mark.is) {
        case "hidden":
          all.push(Decoration.replace({}).range(mark.from, mark.to));
          break;
        case "words": {
          if (mark.from === mark.to) break;
          const attributes: Record<string, string> = {
            ...(mark.about && { title: mark.about }), ...(mark.address && { "data-address": mark.address }),
          };
          all.push(Decoration.mark({ class: `is-${mark.look}`, attributes }).range(mark.from, mark.to));
          break;
        }
        case "sign":
          all.push(Decoration.replace({ widget: new Sign(mark.sign) }).range(mark.from, mark.to));
          break;
        case "line":
          all.push(Decoration.line({ class: `is-${mark.look}` }).range(state.doc.lineAt(mark.from).from));
          break;
        case "lines":
          for (let at = state.doc.lineAt(mark.from).number; at <= state.doc.lineAt(mark.to).number; at += 1) {
            all.push(Decoration.line({ class: `is-${mark.look}` }).range(state.doc.line(at).from));
          }
          break;
        case "inset": {
          const { from, to, key, isBlock, isPassed } = mark;
          if (isBlock && !isPassed && from < to) blocks.push({ from, to });
          const widget = new Inset(key, isBlock);
          all.push(from === to
            ? Decoration.widget({ widget, block: isBlock, side: 1 }).range(from)
            : Decoration.replace({ widget, block: isBlock }).range(from, to));
          break;
        }
      }
    }
    return { hasFocus, set: Decoration.set(all, true), blocks };
  };
  const shown = StateField.define<Shown>({
    create: (state) => show(state, false),
    update: (now, change) => {
      const effect = change.effects.find((effect) => effect.is(again));
      if (!effect && !change.docChanged && !change.selection) return now;
      return show(change.state, effect?.value?.hasFocus ?? now.hasFocus);
    },
    provide: (field) => EditorView.decorations.from(field, ({ set }) => set),
  });
  const change = (view: EditorView, how: (text: string, chosen: Place) => OneChange | null): boolean => {
    const { from, to } = view.state.selection.main;
    const one = how(view.state.doc.toString(), { from, to });
    if (!one) return false;
    view.dispatch({
      changes: { from: one.from, to: one.to, insert: one.insert },
      selection: { anchor: one.chosen.from, head: one.chosen.to },
      scrollIntoView: true,
      userEvent: "input",
    });
    return true;
  };
  /** CodeMirror would go over a block, because it is not a line. */
  const goInto = (view: EditorView, isDown: boolean): boolean => {
    const { main } = view.state.selection;
    if (!main.empty) return false;
    const next = view.moveVertically(main, isDown).head;
    const [first, last] = isDown ? [main.head, next] : [next, main.head];
    const between = view.state.field(shown).blocks.filter(({ from, to }) => from >= first && to <= last);
    const block = isDown ? between[0] : between.at(-1);
    if (!block) return false;
    view.dispatch({ selection: { anchor: isDown ? block.from : block.to }, scrollIntoView: true, userEvent: "select" });
    return true;
  };
  const filesOf = (data: DataTransfer | null) => [...(data?.files ?? [])];
  const written: Extension = writing
    ? [
        history(),
        placeholder(hint),
        keymap.of([
          { key: "Mod-s", run: () => (writing.save(), true) },
          ...Object.entries(writing.keys).map(([key, how]) => ({ key, run: (view: EditorView) => change(view, how) })),
          { key: "ArrowDown", run: (view) => goInto(view, true) },
          { key: "ArrowUp", run: (view) => goInto(view, false) },
          ...defaultKeymap,
          ...historyKeymap,
        ]),
        EditorView.updateListener.of(({ docChanged, state, transactions }) => {
          if (docChanged && !transactions.every(isOurs)) writing.type(state.doc.toString());
        }),
        EditorView.focusChangeEffect.of((_, hasFocus) => again.of({ hasFocus })),
        EditorView.domEventHandlers({
          blur: () => void writing.save(),
          paste: ({ clipboardData }) => {
            const files = filesOf(clipboardData);
            // Some programs give a picture of the text along with it.
            return files.length > 0 && !clipboardData!.types.includes("text/plain") && writing.takeFiles(files);
          },
          drop: (event, view) => {
            const files = filesOf(event.dataTransfer);
            if (files.length === 0) return false;
            event.preventDefault();
            const at = view.posAtCoords({ x: event.clientX, y: event.clientY });
            if (at !== null) view.dispatch({ selection: { anchor: at } });
            return writing.takeFiles(files);
          },
        }),
      ]
    : [EditorState.readOnly.of(true), EditorView.editable.of(false)];
  const extensions: Extension = [
    shown,
    // Only what could change how the others are read. Many languages need the rest.
    highlightSpecialChars({ specialChars: /[\u0000-\u0008\u000b-\u001f\u007f-\u009f\u202a-\u202e\u2066-\u2069\ufeff]/g }),
    EditorView.lineWrapping,
    EditorView.contentAttributes.of({ "aria-label": label }),
    lookOfText,
    written,
  ];
  const known = memory as Memory | null;
  // With what Ctrl-Z needs, but with the hands of now.
  const state = known
    ? known.state.update({ effects: StateEffect.reconfigure.of(extensions) }).state
    : EditorState.create({ doc: text, extensions });
  const view: EditorView = new EditorView({ state, parent: place });
  replace(view, text);
  if (known) view.scrollDOM.scrollTop = known.top;
  return {
    set: (text: string) => replace(view, text),
    focus: () => view.focus(),
    /** Something else than the text decides what it looks like, and that is different now. */
    drawAgain: () => view.dispatch({ effects: again.of(null) }),
    change: (how: (text: string, chosen: Place) => OneChange | null) => change(view, how),
    /** After something else stood in its place. */
    comeBack: () => {
      view.requestMeasure();
      view.focus();
      view.dispatch({ effects: EditorView.scrollIntoView(view.state.selection.main) });
    },
    /** Gives what brings back the cursor. */
    end(): unknown {
      const memory: Memory = { file: label, state: view.state, top: view.scrollDOM.scrollTop };
      isOver = true;
      sizes.disconnect();
      view.destroy();
      return memory;
    },
  };
}

const lookOfText = EditorView.theme(
  {
    "&": { height: "100%", color: colour("text"), fontSize: fonts.size },
    "&.cm-focused": { outline: "none" },
    ".cm-scroller": { fontFamily: fonts.text, lineHeight: "1.6" },
    ".cm-content": { padding: `${gaps.m} 0 ${gaps.xxl}`, caretColor: colour("text") },
    ".cm-line": { padding: `0 ${gaps.l}` },
    ".cm-placeholder": { color: colour("soft") },
    ".cm-specialChar": { color: colour("extreme") },
  },
  { dark: true },
);
