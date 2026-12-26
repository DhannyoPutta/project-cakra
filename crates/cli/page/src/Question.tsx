// What has to be answered before something runs, in place of the chosen card. No button has
// the focus at first, so that nobody says yes by pressing Enter once too often.

import { useEffect, useRef, useState, type Pressed, type ReactNode } from "./react.ts";
import type { Open, Runs } from "./runs.ts";

const isOnNothing = () =>
  document.activeElement === null || document.activeElement === document.body;

export function Question({ open, runs }: { open: Open; runs: Runs }) {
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
      // A hidden panel has only its row.
      const panel = project.querySelector(".step .body") ?? project.querySelector(".dock .hide");
      const next = before?.isConnected ? before : panel;
      if (next instanceof HTMLElement) next.focus();
    };
  }, []);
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
      {open.is === "first" && open.hasChanged && (
        <p className="tone-note">The project changed and now asks for something else, so your yes did not count.</p>
      )}
      <pre className="body" tabIndex={0}>
        {open.is === "heavy" ? open.asks.text : open.text}
      </pre>
      <div className="buttons">
        <Answers key={keyOf(open)} open={open} runs={runs} />
      </div>
    </section>
  );
}

/** Another question has other buttons, also if they are at the same place. */
const keyOf = (open: Open) =>
  open.is === "first" ? open.id : open.is === "heavy" ? open.asks.id : open.is;

/** So long the buttons of a new question do nothing, in milliseconds. A second click on a
 * button that was there before must not answer what nobody has read. */
const PAUSE = 600;

function Answers({ open, runs }: { open: Open; runs: Runs }) {
  const { allow, answer, close, isSending } = runs;
  const [isReady, setReady] = useState(false);
  useEffect(() => {
    const timer = setTimeout(() => setReady(true), PAUSE);
    return () => clearTimeout(timer);
  }, []);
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
