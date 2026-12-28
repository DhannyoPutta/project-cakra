// What has to be answered before something runs, in place of the largest area. No button has
// the focus at first, so that nobody says yes by pressing Enter once too often.

import { Fragment, useEffect, useRef, useState, type Pressed, type ReactNode } from "./react.ts";
import type { Open, Runs } from "./runs.ts";
import type { FirstQuestion, Piece } from "./state.ts";

const isOnNothing = () =>
  document.activeElement === null || document.activeElement === document.body;

type Answering = Pick<Runs, "allow" | "answer" | "close" | "isSending">;

/** Takes the focus while a question is there, and gives it back. */
export function useAsking() {
  const place = useRef<HTMLElement>(null);
  useEffect(() => {
    // If the focus was in the panel, that is gone by now, and the focus is on nothing.
    const before = isOnNothing() ? null : document.activeElement;
    place.current!.focus();
    // The other tabs are in the page too.
    const project = place.current!.closest<HTMLElement>(".project")!;
    return () => {
      // Back to where one was, unless one went somewhere else.
      if (!isOnNothing() || project.hidden) return;
      // Hidden areas have only a row.
      const panel = project.querySelector(".step .body") ?? project.querySelector(".area .hide");
      const next = before?.isConnected ? before : panel;
      if (next instanceof HTMLElement) next.focus();
    };
  }, []);
  return place;
}

export function Question({ open, runs }: { open: Open; runs: Answering }) {
  const place = useAsking();
  const onKeyDown = (event: Pressed) => {
    if (event.key === "Escape") runs.close();
  };
  return (
    <section
      ref={place}
      className="panel step ask"
      role="group"
      aria-label={open.is === "trouble" ? "It did not start" : "A question before it runs"}
      tabIndex={-1}
      onKeyDown={onKeyDown}
    >
      {open.is === "first" && open.changed && <p className="tone-note">{CHANGED[open.changed]}</p>}
      {open.is === "first" ? (
        <Wants question={open.question} />
      ) : (
        <pre className="body" tabIndex={0}>
          {open.is === "heavy" ? open.asks.text : open.text}
        </pre>
      )}
      <div className="buttons">
        <Answers key={keyOf(open)} open={open} runs={runs} />
      </div>
    </section>
  );
}

const CHANGED = {
  open: "The project changed and now asks for something else.",
  answered: "The project changed just before your yes, so nothing ran. This is the new question.",
};

/** What the project wants to do, a row for each. */
function Wants({ question }: { question: FirstQuestion }) {
  const { name, folder, rows, rest } = question;
  const isUsed = ({ is }: Meaning) => rows.some((row) => row.is_command && row.words.some((word) => word.is === is));
  const meanings = LEGEND.filter(isUsed);
  return (
    <div className="body wants" tabIndex={0}>
      <p className="soft code place">{folder}</p>
      <p>
        <strong>{name}</strong> wants to do this on your computer:
      </p>
      <WantRows rows={rows} />
      {meanings.length > 0 && (
        <p className="soft legend">
          {meanings.map(({ is, word, means }) => (
            <span key={is}>
              <span className={`code is-${is}`}>{word}</span> {means}
            </span>
          ))}
        </p>
      )}
      <div>
        {rest.map((line, i) => (
          <p key={i}>
            <Pieces pieces={line} />
          </p>
        ))}
      </div>
    </div>
  );
}

/** Each thing that a project wants to do, in something with the class `wants`. */
export const WantRows = ({ rows }: Pick<FirstQuestion, "rows">) => (
  <div className="rows" role="list">
    {rows.map(({ step, is_command, words, below, notes }, i) => (
      <div key={i} role="listitem">
        <strong>{step}</strong>
        <div>
          <p className={is_command ? "code" : undefined}>
            <Pieces pieces={words} between={is_command ? " " : ""} />
          </p>
          {below.map((line, i) => (
            <p key={i} className="soft">{line}</p>
          ))}
        </div>
        <div>
          {notes.map((note, i) => (
            <p key={i}>
              <Pieces pieces={note} />
            </p>
          ))}
        </div>
      </div>
    ))}
  </div>
);

type Meaning = { is: Piece["is"]; word: string; means: string };

const LEGEND: Meaning[] = [
  { is: "command", word: "command", means: "what is started" },
  { is: "option", word: "--option", means: "how it should work" },
  { is: "plain", word: "parameter", means: "what it works with" },
];

export function Pieces({ pieces, between = "" }: { pieces: Piece[]; between?: string }) {
  return pieces.map(({ text, is }, i) => (
    <Fragment key={i}>
      {i > 0 && between}
      <span className={`is-${is}`}>{text}</span>
    </Fragment>
  ));
}

/** Another question has other buttons, also if they are at the same place. */
const keyOf = (open: Open) =>
  open.is === "first" ? open.question.id : open.is === "heavy" ? open.asks.id : open.is;

/** So long the buttons of a new question do nothing, in milliseconds. A second click on a
 * button that was there before must not answer what nobody has read. */
const PAUSE = 600;

/** Whether `what` has been there long enough to be answered. */
export function useReady(what: string): boolean {
  const [ready, setReady] = useState<string | null>(null);
  useEffect(() => {
    const timer = setTimeout(() => setReady(what), PAUSE);
    return () => clearTimeout(timer);
  }, [what]);
  return ready === what;
}

function Answers({ open, runs }: { open: Open; runs: Answering }) {
  const { allow, answer, close, isSending } = runs;
  const isReady = useReady(keyOf(open));
  const button = (className: string, text: ReactNode, onClick: () => void) => (
    <button type="button" className={className} disabled={isSending || !isReady} onClick={onClick}>
      {text}
    </button>
  );
  switch (open.is) {
    case "first":
      return (
        <>
          {button("go", "Allow", allow)}
          {button("plain", "Do not allow", close)}
        </>
      );
    case "heavy": {
      const { steps, has_rest } = open.asks;
      const what = steps.length === 1 ? steps[0] : "them";
      // The careful answer is the one that stands out, as in the terminal.
      return has_rest ? (
        <>
          {button("go", "Run only the rest", () => answer(false))}
          {button("plain", `Run ${what} too`, () => answer(true))}
          {button("plain", "Run nothing", close)}
        </>
      ) : (
        <>
          {button("go", "Run nothing", close)}
          {button("plain", `Run ${what}`, () => answer(true))}
        </>
      );
    }
    case "trouble":
      return button("plain", "Close", close);
  }
}
