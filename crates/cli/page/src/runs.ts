// What the user can start, stop and allow, and which question is open. Only the server
// decides whether something may run. This never says yes by itself.

import { useEffect, useRef, useState } from "./react.ts";
import { useServer } from "./at.ts";
import { Refusal } from "./server.ts";
import type { Asks, FirstQuestion, State } from "./state.ts";

/** Everything that is out of date, or one step and what it needs. */
export type Order = { step: string | null };

/** What has to be answered or read before anything goes on. */
export type Open =
  | { is: "first"; question: FirstQuestion; hasChanged: boolean }
  | { is: "heavy"; asks: Asks }
  | { is: "trouble"; text: string };

export type Runs = {
  open: Open | null;
  /** One short sentence for next to the button. */
  said: string | null;
  isSending: boolean;
  start: (order: Order) => void;
  stop: () => void;
  /** The yes to the first question. Then what was wanted runs. */
  allow: () => void;
  /** The answer to the question about heavy steps: with them, or only the rest. */
  answer: (withThem: boolean) => void;
  /** Whether light SQL runs by itself from now on. */
  turnLight: (isOn: boolean) => void;
  /** Closes what is open. Nothing runs. */
  close: () => void;
};

/** `save` saves what is typed, and gives the steps for which that is not possible. */
export function useRuns(state: State, save: () => Promise<string[]>): Runs {
  const { question, asks, run } = state;
  const { post } = useServer();
  /** What waits for the first yes. */
  const [wanted, setWanted] = useState<Order | null>(null);
  /** What is on the screen. A yes counts for this and for nothing newer. */
  const [shown, setShown] = useState(question);
  const [hasChanged, setChanged] = useState(false);
  const [closed, setClosed] = useState<string | null>(null);
  const [trouble, setTrouble] = useState<string | null>(null);
  const [said, say] = useState<string | null>(null);
  const [isSending, setSending] = useState(false);

  // Somebody said yes in the terminal in the meantime. A question that was never there can
  // still be on its way.
  const before = useRef(question);
  useEffect(() => {
    if (before.current !== null && question === null) setWanted(null);
    before.current = question;
  }, [question]);

  useEffect(() => {
    if (!wanted || !question || question.id === shown?.id) return;
    setShown(question);
    // The first one that is shown is no other one.
    setChanged(shown !== null);
  }, [wanted, question]);

  /** Sends one thing at a time, and says what went wrong. */
  const send = async (work: () => Promise<void>) => {
    if (isSending) return;
    setSending(true);
    setTrouble(null);
    say(null);
    try {
      await work();
    } catch (error) {
      setTrouble(
        error instanceof Refusal ? error.message : "`cakrawala board` does not answer.",
      );
    } finally {
      setSending(false);
    }
  };
  const ask = (order: Order) => {
    setWanted(order);
    setShown(question);
    setChanged(false);
  };
  const go = async (order: Order, heavy?: { id: string; allow: boolean }) => {
    // Or it would run what was there before the last keys.
    const [unsaved] = await save();
    if (unsaved !== undefined) {
      setWanted(null);
      return setTrouble(`The code of ${unsaved} is not saved yet, so nothing ran. Its Code tab says why.`);
    }
    try {
      const began = await post<{ started: boolean }>("/run", { ...order, heavy });
      setWanted(null);
      // The question comes with the state. It shows again, also if it was closed before.
      if (!began.started) setClosed(null);
    } catch (error) {
      if (!(error instanceof Refusal)) throw error;
      if (error.error === "asks_first") ask(order);
      // The page lists them already.
      else if (error.error !== "mistakes") throw error;
    }
  };

  const open = (): Open | null => {
    if (trouble !== null) return { is: "trouble", text: trouble };
    if (wanted && question && shown) return { is: "first", question: shown, hasChanged };
    if (asks && run === null && asks.id !== closed) return { is: "heavy", asks };
    return null;
  };

  return {
    open: open(),
    said,
    isSending,
    start: (order) => {
      if (question === null) return void send(() => go(order));
      setTrouble(null);
      say(null);
      ask(order);
    },
    stop: () => {
      post("/stop", {}).catch((error) => {
        // It ended by itself just now.
        if (error instanceof Refusal && error.error === "no_run") return;
        setTrouble("Could not stop the run. Press Ctrl-C in the terminal where you started the board.");
      });
    },
    allow: () =>
      void send(async () => {
        if (!wanted || !shown) return;
        try {
          await post("/allow", { id: shown.id });
        } catch (error) {
          if (!(error instanceof Refusal) || error.error !== "question_changed") throw error;
          // The new one comes with the state.
          return setChanged(true);
        }
        await go(wanted);
      }),
    answer: (withThem) =>
      void send(async () => {
        if (asks) await go({ step: asks.step }, { id: asks.id, allow: withThem });
      }),
    turnLight: (isOn) => {
      post("/light", { on: isOn }).catch((error) => {
        setTrouble(error instanceof Refusal ? error.message : "`cakrawala board` does not answer.");
      });
    },
    close: () => {
      // It may be starting right now.
      if (isSending) return;
      if (trouble === null) say("Nothing ran.");
      setTrouble(null);
      setWanted(null);
      if (!asks) return;
      setClosed(asks.id);
      // Or its tab would go on saying that it waits for an answer.
      post("/dismiss", { id: asks.id }).catch(() => {});
    },
  };
}
