// Shows and changes code. The only file that knows CodeMirror, so that it can be replaced in
// one place, as with React (D34).

import { defaultKeymap, history, historyKeymap, indentWithTab } from "@codemirror/commands";
import { python } from "@codemirror/lang-python";
import { PostgreSQL, sql } from "@codemirror/lang-sql";
import { bracketMatching, HighlightStyle, indentOnInput, indentUnit, StreamLanguage, syntaxHighlighting } from "@codemirror/language";
import { powerShell } from "@codemirror/legacy-modes/mode/powershell";
import { r } from "@codemirror/legacy-modes/mode/r";
import { shell } from "@codemirror/legacy-modes/mode/shell";
import { EditorState, Transaction, type Extension } from "@codemirror/state";
import { Decoration, EditorView, highlightActiveLine, highlightSpecialChars, keymap, lineNumbers } from "@codemirror/view";
import { tags } from "@lezer/highlight";
import { mirror } from "../mirror.ts";
import { theme } from "../theme.ts";

const { colours, fonts } = theme;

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
  { tag: [tags.keyword, tags.operatorKeyword, tags.modifier], color: colours.codeWord },
  { tag: [tags.string, tags.special(tags.string)], color: colours.codeText },
  { tag: [tags.number, tags.bool, tags.null], color: colours.codeNumber },
  { tag: tags.comment, color: colours.soft, fontStyle: "italic" },
]);

const look = EditorView.theme(
  {
    "&": { height: "100%", color: colours.text, fontSize: fonts.point },
    "&.cm-focused": { outline: "none" },
    ".cm-scroller": { fontFamily: fonts.code, lineHeight: "1.6" },
    ".cm-content": { padding: "0 0 12px", caretColor: colours.text },
    ".cm-line": { padding: "0 14px 0 8px" },
    ".cm-gutters": { background: colours.panel, border: "0", color: colours.lineNumber },
    ".cm-lineNumbers .cm-gutterElement": { minWidth: "34px", padding: "0 6px 0 14px" },
    ".cm-activeLine": { background: "none" },
    "&.cm-focused .cm-activeLine": { background: colours.card },
    "&.cm-focused .cm-matchingBracket": { background: colours.edge },
    "&.cm-focused .cm-nonmatchingBracket": { background: "none" },
    ".cm-differs": { background: colours.differs },
    ".cm-specialChar": { color: colours.extreme },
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

export type Editor = ReturnType<typeof edit>;

export function edit(place: HTMLElement, { file, text, memory, type, save, run }: Hands) {
  mirrored ??= mirror(document.head);
  const isOurs = (change: Transaction) => change.annotation(Transaction.remote) === true;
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
  /** The file changed from outside. What is the same stays, with the cursor. */
  const set = (text: string) => {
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
  };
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
