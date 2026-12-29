// While the board shows an earlier run: the line at the top that says so, and the question
// before the project becomes like that again.

import "./history.css";
import { Named } from "../Named.tsx";
import { Button, Buttons } from "../parts/Button.tsx";
import { Question } from "../parts/Question.tsx";
import { backWords, whenOf, type Back, type Then } from "./history.ts";
import type { History } from "./useHistory.ts";

type Props = {
  then: Then;
  history: History;
  /** Shows the tab with the history. */
  onCompare: () => void;
};

export function Top({ then: { past }, history, onCompare }: Props) {
  const { leave, ask, isSending } = history;
  return (
    <section className="panel past-line" aria-label="An earlier run">
      <p role="status">
        <span className="tone-note">You are looking at {whenOf(past.at).whole}.</span>{" "}
        <span className="soft">Nothing here can change.</span>
      </p>
      <Buttons>
        <Button onClick={onCompare}>Compare with now</Button>
        <Button isOff={isSending} onClick={() => void ask()}>Bring it back</Button>
        <Button
          kind="main"
          onClick={(event) => {
            // The button goes away.
            event.currentTarget.closest(".project")!.querySelector<HTMLElement>(".canvas")?.focus({ preventScroll: true });
            leave();
          }}
        >
          Back to now
        </Button>
      </Buttons>
    </section>
  );
}

/** In place of the largest area, as the question before a run. */
export function AskBack({ back, history }: { back: Back; history: History }) {
  const { bringBack, close, isSending } = history;
  const { is_empty } = back;
  return (
    <Question
      className="ask"
      about="Bring back an earlier run"
      title={<>Bring back the project of {whenOf(back.run.at).whole}?</>}
      isLong
      acts={(
        <>
          {!is_empty && <Button kind="main" isOff={isSending} onClick={() => void bringBack()}>Bring it back</Button>}
          <Button onClick={close}>{is_empty ? "Close" : "Cancel"}</Button>
        </>
      )}
      onLeave={close}
    >
      <div className="wants">
        {backWords(back).map((words, i) => <p key={i}><Named text={words} /></p>)}
        {!is_empty && <p className="soft">Your version of now is kept in the history.</p>}
      </div>
    </Question>
  );
}
