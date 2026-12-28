// What somebody can do with the tries of a project, and which question about one is open.
// Only the server decides whether something may run. This never says yes by itself.

import { useServer } from "../at.ts";
import { useEffect, useRef, useState } from "../react.ts";
import type { Open, Runs } from "../runs.ts";
import { Refusal } from "../server.ts";
import type { State } from "../state.ts";
import { Typed, type Language, type Text, type Try } from "./tries.ts";

/** What somebody clicked for. `answered` is the question that has its answer. */
type Wanted = { id: number; answered: string | null; hasChanged: boolean };

export type Tries = ReturnType<typeof useTries>;

export function useTries({ tries }: Pick<State, "tries">, say: (said: string) => void) {
  const { post } = useServer();
  const all = useRef(new Map<number, Typed>());
  /** The one that was made here just now. */
  const [newest, setNewest] = useState<number | null>(null);
  const [wanted, setWanted] = useState<Wanted | null>(null);
  const [isSending, setSending] = useState(false);
  useEffect(() => {
    const warn = (event: BeforeUnloadEvent) => {
      if (![...all.current.values()].some((typed) => typed.isUnsaved)) return;
      // The browser asks whether to leave. Until the answer, it is mostly saved.
      event.preventDefault();
      for (const typed of all.current.values()) void typed.flush();
    };
    window.addEventListener("beforeunload", warn);
    return () => window.removeEventListener("beforeunload", warn);
  }, []);

  // One that was deleted somewhere else has nothing to save any more.
  useEffect(() => {
    const gone = [...all.current.keys()].filter((id) => !tries.some((one) => one.id === id));
    for (const id of gone) all.current.delete(id);
  }, [tries]);

  const of = (one: Try): Typed => {
    let typed = all.current.get(one.id);
    if (!typed) {
      typed = new Typed(one, (text: Text) => post(`/tries/${one.id}`, text));
      all.current.set(one.id, typed);
    }
    return typed;
  };
  const wordsOf = (error: unknown) =>
    error instanceof Refusal ? error.message : "`cakrawala board` does not answer.";
  const act = async (work: () => Promise<unknown>): Promise<boolean> => {
    setSending(true);
    try {
      await work();
      return true;
    } catch (error) {
      say(wordsOf(error));
      return false;
    } finally {
      setSending(false);
    }
  };
  const go = async (id: number, allow: string | null = null) => {
    const typed = all.current.get(id);
    // Or it would run what was there before the last keys.
    if (typed && !(await typed.flush())) throw new Refusal("trouble", typed.trouble!);
    try {
      await post(`/tries/${id}/run`, { allow });
    } catch (error) {
      // The answer to a question would start nothing now.
      setWanted(null);
      throw error;
    }
  };

  const asking = tries.find(({ id }) => id === wanted?.id);
  const open = (): Open | null => {
    if (!wanted || !asking || asking.is_running || of(asking).isUnsaved) return null;
    const { question, asks } = asking;
    if (question && question.id !== wanted.answered) return { is: "first", question, changed: wanted.hasChanged ? "answered" : null };
    if (asks && asks.id !== wanted.answered) return { is: "heavy", asks };
    return null;
  };
  const shown = open();
  const answering: Pick<Runs, "allow" | "answer" | "close" | "isSending"> = {
    isSending,
    allow: () =>
      void act(async () => {
        if (!wanted || shown?.is !== "first") return;
        const { id } = shown.question;
        try {
          await post(`/tries/${wanted.id}/allow`, { id });
        } catch (error) {
          if (!(error instanceof Refusal) || error.error !== "question_changed") throw error;
          // The new one comes with the state.
          return setWanted({ ...wanted, answered: id, hasChanged: true });
        }
        setWanted({ ...wanted, answered: id });
        await go(wanted.id);
      }),
    answer: (withIt) => {
      if (!wanted || shown?.is !== "heavy" || !withIt) return setWanted(null);
      const { id } = shown.asks;
      setWanted({ ...wanted, answered: id });
      void act(() => go(wanted.id, id));
    },
    close: () => isSending || setWanted(null),
  };

  return {
    of,
    newest,
    /** It has the cursor now, and gets it only once. */
    met: () => setNewest(null),
    /** What has to be answered before one of them runs. */
    open: shown,
    answering,
    isSending,
    add: (language: Language) =>
      act(async () => {
        setNewest((await post<{ id: number }>("/tries", { language })).id);
      }),
    run: (id: number) =>
      act(async () => {
        setWanted({ id, answered: null, hasChanged: false });
        await go(id);
      }),
    /** Saves all of them. Gives why that is not possible, or nothing. */
    flush: async (): Promise<string | null> => {
      const done = [...all.current].map(async ([id, typed]) => (!typed.isUnsaved || (await typed.flush()) ? [] : [id]));
      const [id] = (await Promise.all(done)).flat();
      return id === undefined ? null : `Try ${id} is not saved yet. The Scratchpad tab says why.`;
    },
    /** Its text is another one now, so what was asked is not the question any more. */
    forgetWish: (id: number) => setWanted((wanted) => (wanted?.id === id ? null : wanted)),
    stop: (id: number) => act(() => post(`/tries/${id}/stop`, {})),
    remove: (id: number) =>
      act(async () => {
        await post(`/tries/${id}/delete`, {});
        all.current.delete(id);
      }),
    /** Gives why there is no step, or nothing if there is one. */
    makeStep: async (id: number, name: string): Promise<string | null> => {
      const typed = all.current.get(id);
      if (typed && !(await typed.flush())) return typed.trouble;
      try {
        await post(`/tries/${id}/step`, { name });
        all.current.delete(id);
        return null;
      } catch (error) {
        return wordsOf(error);
      }
    },
  };
}
