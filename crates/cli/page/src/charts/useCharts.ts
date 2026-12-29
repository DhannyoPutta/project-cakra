// What somebody can do with the charts of the canvas, and the one that they are working on. None
// of it runs a step.

import { useServer } from "../at.ts";
import type { Place } from "../canvas/layout.ts";
import { useEffect, useState } from "../react.ts";
import { fetchParts, Refusal } from "../server.ts";
import type { PartKind } from "../views/making.ts";
import { EMPTY, finished, isSame, showsOf, type Shows, type View } from "../views/views.ts";
import { cardIn, idOf, isWrong, type Change } from "./charts.ts";

/** A chart that will be another one, or one that is not in a file yet and asks for something. */
export type Draft = { chart: string | null; before: Shows; shows: Shows; place: Place | null };

export type Charting = ReturnType<typeof useCharts>;

/** `onGone` hears of a chart that was deleted, with the number that takes it back. */
export function useCharts(charts: View[], say: (said: string) => void, onGone: (chart: View, id: number) => void) {
  const { post } = useServer();
  const [draft, setDraft] = useState<Draft | null>(null);
  const [isSending, setSending] = useState(false);
  const [parts, setParts] = useState<PartKind[]>([]);
  // The board says that it does not answer by itself.
  useEffect(() => void fetchParts().then(setParts, () => {}), []);
  /** Gives the name of the card, or why nothing is different. */
  const send = async (change: Change, place: Place | null = null): Promise<{ id: string; undo?: number | undefined } | { why: string }> => {
    setSending(true);
    try {
      const { chart, undo } = await post<{ chart: string; undo?: number }>("/charts", { change, place });
      return { id: idOf(chart), undo };
    } catch (error) {
      return { why: error instanceof Refusal ? error.message : "`cakrawala board` does not answer." };
    } finally {
      setSending(false);
    }
  };
  return {
    /** What there is to choose from. Nothing until the server said it. */
    parts,
    draft,
    isSending,
    add: (shows: Shows, place: Place | null) => send({ do: "add", shows }, place),
    delete: async (chart: View) => {
      const done = await send({ do: "delete", chart: chart.name, version: chart.version });
      if ("why" in done) say(done.why);
      else if (done.undo !== undefined) onGone(chart, done.undo);
    },
    change: (chart: View) => {
      const card = cardIn(chart);
      if (isWrong(card)) return;
      const before = showsOf(card);
      setDraft({ chart: chart.name, before, shows: before, place: null });
    },
    /** One that needs something before it can be drawn. */
    begin: (shows: Partial<Shows>, place: Place | null) => setDraft({ chart: null, before: EMPTY, shows: { ...EMPTY, ...shows }, place }),
    /** `how` gets what is there then, because the columns of a table can come later. */
    write: (how: (shows: Shows) => Shows) => setDraft((draft) => draft && { ...draft, shows: how(draft.shows) }),
    drop: () => setDraft(null),
    save: async (): Promise<{ id: string } | { why: string }> => {
      const { chart, before, shows, place } = draft!;
      const now = charts.find(({ name }) => name === chart);
      const card = now && cardIn(now);
      if (chart !== null && (!card || isWrong(card) || !isSame(card, before))) {
        return { why: "This chart changed in the file in the meantime. Press Cancel to see what it is now." };
      }
      const done = await send(now ? { do: "set", chart: now.name, version: now.version, shows: finished(shows) } : { do: "add", shows: finished(shows) }, place);
      if ("id" in done) setDraft(null);
      return done;
    },
  };
}
