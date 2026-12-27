// What somebody can do with the views of a project, and the card that they are working on. It
// is here and not in the tab, so that nothing is lost when another tab is opened.

import { useServer } from "../at.ts";
import { useEffect, useState } from "../react.ts";
import { Refusal } from "../server.ts";
import { EMPTY, finished, placeOf, showsOf, type Change, type Shows, type View } from "./views.ts";

/** A card that is not in the file yet, or that will be another one. */
export type Draft = { view: string; at: number | null; before: Shows; shows: Shows };

export type Viewing = ReturnType<typeof useViews>;

export function useViews(views: View[], say: (said: string) => void) {
  const { post } = useServer();
  const [picked, pick] = useState<string | null>(null);
  const [draft, setDraft] = useState<Draft | null>(null);
  const [isSending, setSending] = useState(false);
  /** Gives why nothing is different, or nothing if it is done. */
  const send = async (change: Change): Promise<string | null> => {
    setSending(true);
    try {
      const { view } = await post<{ view: string }>("/views", change);
      pick(view);
      return null;
    } catch (error) {
      return error instanceof Refusal ? error.message : "`cakrawala board` does not answer.";
    } finally {
      setSending(false);
    }
  };
  const tell = async (change: Change) => {
    const why = await send(change);
    if (why !== null) say(why);
  };
  const first = views[0]?.name ?? null;
  // Another file that comes before it later does not take its place.
  useEffect(() => {
    if (picked === null) pick(first);
  }, [picked, first]);
  const shown = views.find(({ name }) => name === picked) ?? views[0] ?? null;
  return {
    views,
    /** The one that is open. */
    shown,
    pick,
    /** Of the view that is open. */
    draft: draft?.view === shown?.name ? draft : null,
    isSending,
    addView: (title: string) => send({ do: "add_view", title }),
    deleteView: ({ name, version }: View) => tell({ do: "delete_view", view: name, version }),
    deleteCard: ({ name, version }: View, at: number) => tell({ do: "delete_card", view: name, version, at }),
    begin: (view: View, at: number | null) => {
      pick(view.name);
      const before = at === null ? EMPTY : showsOf(view.cards[at]!);
      setDraft({ view: view.name, at, before, shows: before });
    },
    /** `how` gets what is there then, because the columns of a table can come later. */
    write: (how: (shows: Shows) => Shows) => setDraft((draft) => draft && { ...draft, shows: how(draft.shows) }),
    drop: () => setDraft(null),
    save: async (view: View): Promise<string | null> => {
      if (!draft) return null;
      const shows = finished(draft.shows);
      const at = draft.at === null ? null : placeOf(view.cards, draft.at, draft.before);
      if (draft.at !== null && at === null) {
        return "This card changed in the file in the meantime. Press Cancel to see what it is now.";
      }
      const why = await send(
        at === null
          ? { do: "add_card", view: view.name, shows }
          : { do: "set_card", view: view.name, version: view.version, at, shows },
      );
      if (why === null) setDraft(null);
      return why;
    },
  };
}
