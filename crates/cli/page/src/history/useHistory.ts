// What somebody does with the earlier runs of a project: the list, the run that the board
// shows, the two that are compared, and the question before one comes back. It is here and not
// in the tab, so that nothing is lost when another tab is opened.

import { useServer } from "../at.ts";
import { useEffect, useMemo, useRef, useState } from "../react.ts";
import { Refusal, type Server } from "../server.ts";
import { joined, longer, whenOf, type Back, type List, type Pair, type Room, type Then } from "./history.ts";

export type History = ReturnType<typeof useHistory>;

/** How often it asks again while the values of old runs are still read. */
const TIMES = 20;

const whyOf = (error: unknown) =>
  error instanceof Refusal ? error.message : "`cakrawala board` does not answer.";

/** `flush` saves what was typed, and gives the steps where that is not possible. */
export function useHistory(say: (said: string) => void, flush: () => Promise<string[]>) {
  const server = useServer();
  const [list, setList] = useState<List | null>(null);
  const [problem, setProblem] = useState<string | null>(null);
  const [then, setThen] = useState<Then | null>(null);
  const [pair, compare] = useState<Pair | null>(null);
  const [answered, setAsked] = useState<Back | null>(null);
  // The answer can come after somebody left the run, or while another one is shown.
  const asked = then && answered?.run.id === then.past.id ? answered : null;
  const [isSending, setSending] = useState(false);
  /** Only the last click counts, however long the answers take. */
  const looking = useRef<AbortController | null>(null);
  useEffect(() => () => looking.current?.abort(), []);

  const refresh = async (signal: AbortSignal) => {
    for (let times = 0; times < TIMES; times += 1) {
      try {
        const next = await server.get<List>("/history", {}, signal);
        if (signal.aborted) return;
        setProblem(null);
        setList((old) => joined(old, next));
        if (next.is_whole) return;
      } catch (error) {
        if (!signal.aborted) setProblem(whyOf(error));
        return;
      }
    }
  };
  /** Does one thing at a time, and says what went wrong. */
  const act = async (work: () => Promise<void>) => {
    if (isSending) return;
    setSending(true);
    try {
      await work();
    } catch (error) {
      say(whyOf(error));
    } finally {
      setSending(false);
    }
  };
  const leave = () => {
    looking.current?.abort();
    looking.current = null;
    setThen(null);
    setAsked(null);
    compare(null);
  };
  return {
    list,
    problem,
    refresh,
    more: () => act(async () => {
      const last = list?.runs.at(-1);
      if (!last) return;
      const next = await server.get<List>("/history", { before: last.id });
      setList((old) => old && longer(old, next));
    }),
    /** The project as it was in the run that the board shows, or nothing for now. */
    then,
    /** Where its results and its code are. */
    server: useMemo((): Server => (then ? server.asOf(then.past.id) : server), [server, then?.past.id]),
    look: async (id: number) => {
      looking.current?.abort();
      const { signal } = (looking.current = new AbortController());
      setAsked(null);
      try {
        const next = await server.get<Then>(`/history/${id}`, {}, signal);
        if (signal.aborted) return;
        setThen(next);
        compare((pair) => pair && { ...pair, one: id });
      } catch (error) {
        if (!signal.aborted) say(whyOf(error));
      }
    },
    leave,
    star: (id: number, on: boolean) => act(async () => {
      const { has_star } = await server.post<{ has_star: boolean }>(`/history/${id}/star`, { on });
      setList((list) => list && {
        ...list, runs: list.runs.map((run) => (run.id === id ? { ...run, has_star } : run)),
      });
    }),
    /** Gives why it is not changed, or nothing if it is. */
    limit: async (limit: string): Promise<string | null> => {
      try {
        const room = await server.post<Room>("/history/limit", { limit });
        setList((list) => list && { ...list, room });
        return null;
      } catch (error) {
        return whyOf(error);
      }
    },
    pair,
    compare,
    /** What would happen if the run came back, once somebody asked for that. */
    asked,
    ask: () => act(async () => {
      if (!then) return;
      const open = await flush();
      if (open.length > 0) {
        return say(`The code of ${open.join(", ")} is not saved yet. Its Code tab says why, after a click on Back to now.`);
      }
      setAsked(await server.get<Back>(`/history/${then.past.id}/back`));
    }),
    close: () => setAsked(null),
    bringBack: () => act(async () => {
      if (!asked) return;
      const { id, run } = asked;
      try {
        await server.post(`/history/${run.id}/back`, { id });
        leave();
        say(`The project is as it was at ${whenOf(run.at).whole}. What you had before is in the history.`);
      } catch (error) {
        // Whoever changed something in the meantime sees what it is about now.
        setAsked(null);
        throw error;
      }
    }),
    isSending,
  };
}
