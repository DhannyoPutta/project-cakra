// While the board shows an earlier run: the line at the top that says so, and the question
// before the project becomes like that again.

import "./history.css";
import { Named } from "../Named.tsx";
import { useAsking } from "../Question.tsx";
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
      <div className="buttons">
        <button type="button" className="plain" onClick={onCompare}>Compare with now</button>
        <button type="button" className="plain" disabled={isSending} onClick={() => void ask()}>Bring it back</button>
        <button
          type="button"
          className="go"
          onClick={(event) => {
            // The button goes away.
            event.currentTarget.closest(".project")!.querySelector<HTMLElement>(".canvas")?.focus({ preventScroll: true });
            leave();
          }}
        >
          Back to now
        </button>
      </div>
    </section>
  );
}

/** In place of the largest area, as the question before a run. */
export function AskBack({ back, history }: { back: Back; history: History }) {
  const { bringBack, close, isSending } = history;
  // No button has the focus, so that nobody says yes by pressing Enter once too often.
  const place = useAsking();
  const { is_empty } = back;
  return (
    <section
      ref={place}
      className="panel step ask"
      role="group"
      aria-label="Bring back an earlier run"
      tabIndex={-1}
      onKeyDown={(event) => event.key === "Escape" && close()}
    >
      <div className="body wants" tabIndex={0}>
        <p><strong>Bring back the project of {whenOf(back.run.at).whole}?</strong></p>
        {backWords(back).map((words, i) => <p key={i}><Named text={words} /></p>)}
        {!is_empty && <p className="soft">Your version of now is kept in the history.</p>}
      </div>
      <div className="buttons">
        {!is_empty && (
          <button type="button" className="go" disabled={isSending} onClick={() => void bringBack()}>Bring it back</button>
        )}
        <button type="button" className="plain" onClick={close}>{is_empty ? "Close" : "Cancel"}</button>
      </div>
    </section>
  );
}
