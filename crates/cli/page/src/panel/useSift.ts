// Gets the rows of a table from the server, in the order and with the filters of the user.

import { useServer } from "../at.ts";
import { useEffect, useMemo, useRef, useState } from "../react.ts";
import type { Asks, Server } from "../server.ts";
import type { Result, Step } from "../state.ts";
import { versionOf, type Seen } from "./Panel.tsx";
import { deedOf, NOTHING, questionOf, type Deed, type Sift } from "./sift.ts";
import type { Rows } from "./Table.tsx";

/** So long nothing is asked while somebody types, in milliseconds. */
const PAUSE = 250;
/** After so long it says that it works, and can be stopped. */
const SLOW = 700;

/** The same as long as a table is, also after something else in the project changed. Not for a
 * large file with data that has other rows now, which nobody counts. */
const whichOf = ({ rows, results, standing: { ran_at } }: Step) => JSON.stringify([rows, results, ran_at]);

/** How a table was seen last, and which one may be read as a whole. */
type Last = { sift: Sift; known: string | null };

/** Of each table, or it would be another one after a look at the code. */
const seenLast = new WeakMap<Server, Map<string, Last>>();

/** A table that is large enough that somebody has to say yes before all of it is read. */
export type Before = { asks: Asks; deed: Deed; go: () => void };

export function useSift(step: Seen, result: Result) {
  const server = useServer();
  const version = versionOf(step);
  const which = whichOf(step);
  const own = useMemo(() => {
    const all = seenLast.get(server) ?? new Map<string, Last>();
    seenLast.set(server, all);
    const key = JSON.stringify([step.name, result.name]);
    const last = all.get(key) ?? { sift: NOTHING, known: null };
    all.set(key, last);
    return last;
  }, [server, step.name, result.name]);
  const [sift, setSift] = useState<Sift>(own.sift);
  const [table, setTable] = useState<Rows | null>(null);
  const [problem, setProblem] = useState<string | null>(null);
  const [before, setBefore] = useState<Before | null>(null);
  const [isSlow, setIsSlow] = useState(false);
  /** The one that the rows are from, and what was asked for them. */
  const shown = useRef<{ sift: Sift; asked: string | null }>({ sift: NOTHING, asked: null });
  const loading = useRef<AbortController | null>(null);
  const isTyped = useRef(false);

  const question = questionOf(sift);
  const isPlain = question.sort === null && question.filters.length === 0 && question.search === "";
  const asked = JSON.stringify([version, isPlain ? null : question]);

  const change = (next: Sift, typed = false) => {
    isTyped.current = typed;
    own.sift = next;
    setSift(next);
  };

  const read = async (from: number, most: number | undefined, signal: AbortSignal) => {
    const about = { from, ...(most !== undefined && { most }) };
    if (isPlain) return server.read<Rows>(step.name, "rows", { result: result.name, ...about }, signal);
    const knows = own.known === which;
    return server.sifted(step.name, { result: result.name, ...about, sift: question, knows }, signal);
  };

  /** The next rows, or from 0 as many as there are, all new. */
  const more = (from: number, most?: number) => {
    loading.current?.abort();
    const stop = new AbortController();
    loading.current = stop;
    const slow = setTimeout(() => stop.signal.aborted || setIsSlow(true), SLOW);
    const isOver = () => {
      clearTimeout(slow);
      if (stop.signal.aborted) return true;
      loading.current = null;
      setIsSlow(false);
      return false;
    };
    read(from, most, stop.signal).then(
      (next) => {
        if (isOver()) return;
        setProblem(null);
        if ("asks" in next) {
          setBefore({
            asks: next.asks,
            deed: deedOf(shown.current.sift, sift),
            go: () => {
              own.known = which;
              setBefore(null);
              more(from, most);
            },
          });
          return;
        }
        if (!isPlain) own.known = which;
        shown.current = { sift, asked };
        // Only the first page counts them.
        setTable((table) =>
          table && from > 0
            ? { ...next, all_rows: table.all_rows, fits: table.fits, rows: [...table.rows, ...next.rows] }
            : next,
        );
      },
      (error) => isOver() || setProblem(error.message),
    );
  };

  const last = useRef(version);
  useEffect(() => {
    const isNewer = last.current !== version;
    last.current = version;
    setBefore(null);
    setIsSlow(false);
    // Such as after somebody stopped, or put back what was there.
    if (shown.current.asked === asked) return setProblem(null);
    const wait = setTimeout(
      () => {
        // As many as there were, or the place where somebody reads would be gone.
        more(0, isNewer && table ? table.rows.length : undefined);
      },
      isTyped.current ? PAUSE : 0,
    );
    isTyped.current = false;
    return () => {
      clearTimeout(wait);
      // Also what a yes started.
      loading.current?.abort();
      loading.current = null;
    };
  }, [asked]);

  return {
    sift, table, problem, before, isSlow, change,
    more: () => {
      // These rows are of something else as soon as somebody changes it.
      const isSame = shown.current.asked === asked;
      if (isSame && !loading.current && !before && !problem && table?.has_more) more(table.rows.length);
    },
    /** Back to what shows. */
    stop: () => {
      loading.current?.abort();
      loading.current = null;
      setIsSlow(false);
      setBefore(null);
      change(shown.current.sift);
    },
    knows: () => own.known === which,
    know: () => {
      own.known = which;
    },
    askFirst: setBefore,
  };
}
