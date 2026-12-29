// What has to be answered before something runs, in place of the largest area.

import "./asking.css";
import { Button } from "./parts/Button.tsx";
import { Message } from "./parts/Message.tsx";
import { Question, useReady } from "./parts/Question.tsx";
import { Fragment, type ReactNode } from "./react.ts";
import type { Open, Runs } from "./runs.ts";
import type { FirstQuestion, Piece } from "./state.ts";

type Answering = Pick<Runs, "allow" | "answer" | "close" | "isSending">;

export const Asking = ({ open, runs }: { open: Open; runs: Answering }) => (
  <Question
    className="ask"
    about={open.is === "trouble" ? "It did not start" : "A question before it runs"}
    isLong
    acts={<Answers key={keyOf(open)} open={open} runs={runs} />}
    onLeave={runs.close}
  >
    {open.is === "first" && open.changed && <Message is="note">{CHANGED[open.changed]}</Message>}
    {open.is === "first" ? <Wants question={open.question} /> : <pre>{open.is === "heavy" ? open.asks.text : open.text}</pre>}
  </Question>
);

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
    <div className="wants">
      <div>
        <p className="soft code">{folder}</p>
        <p>
          <strong>{name}</strong> wants to do this on your computer:
        </p>
      </div>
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

function Answers({ open, runs }: { open: Open; runs: Answering }) {
  const { allow, answer, close, isSending } = runs;
  const isReady = useReady(keyOf(open));
  const button = (kind: "main" | "plain", text: ReactNode, onClick: () => void) => (
    <Button kind={kind} isOff={isSending || !isReady} onClick={onClick}>{text}</Button>
  );
  switch (open.is) {
    case "first":
      return (
        <>
          {button("main", "Allow", allow)}
          {button("plain", "Do not allow", close)}
        </>
      );
    case "heavy": {
      const { steps, has_rest } = open.asks;
      const what = steps.length === 1 ? steps[0] : "them";
      // The careful answer is the one that stands out, as in the terminal.
      return has_rest ? (
        <>
          {button("main", "Run only the rest", () => answer(false))}
          {button("plain", `Run ${what} too`, () => answer(true))}
          {button("plain", "Run nothing", close)}
        </>
      ) : (
        <>
          {button("main", "Run nothing", close)}
          {button("plain", `Run ${what}`, () => answer(true))}
        </>
      );
    }
    case "trouble":
      return button("plain", "Close", close);
  }
}
