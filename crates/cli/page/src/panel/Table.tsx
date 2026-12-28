// The rows of a table. More come before one has scrolled to the end.

import { useEffect, useRef, useState } from "../react.ts";
import { useServer } from "../at.ts";
import { count, type Result } from "../state.ts";
import { cellWords, kindOf } from "./kinds.ts";
import { Note, sentence, versionOf, type Seen } from "./Panel.tsx";

export type Rows = {
  columns: { name: string; type: string }[];
  more_columns: number;
  rows: (string | null)[][];
  has_more: boolean;
};

/** So many pixels before the end, the next rows are fetched. */
const EARLY = 300;

export function Table({ step, result }: { step: Seen; result: Result }) {
  const { read } = useServer();
  const [table, setTable] = useState<Rows | null>(null);
  const [problem, setProblem] = useState<string | null>(null);
  const loading = useRef<AbortController | null>(null);
  const end = useRef<HTMLDivElement>(null);

  /** The next rows, or from 0 as many as there are, all new. */
  const more = (from: number) => {
    if (loading.current) return;
    const stop = new AbortController();
    loading.current = stop;
    const about = { result: result.name, from };
    const again = from === 0 && table ? { ...about, most: table.rows.length } : about;
    read<Rows>(step.name, "rows", again, stop.signal).then(
      (next) => {
        if (stop.signal.aborted) return;
        loading.current = null;
        setProblem(null);
        setTable((table) =>
          table && from > 0 ? { ...next, rows: [...table.rows, ...next.rows] } : next,
        );
      },
      (error) => {
        if (stop.signal.aborted) return;
        loading.current = null;
        setProblem(error.message);
      },
    );
  };
  useEffect(() => {
    more(0);
    return () => {
      loading.current?.abort();
      loading.current = null;
    };
  }, [versionOf(step)]);
  useEffect(() => {
    if (!table?.has_more || problem) return;
    // The panel scrolls, and this looks for the end of the table in it.
    const watch = new IntersectionObserver(
      // Several can come at once after a quick scroll, and only the last one is how it is now.
      (seen) => seen.at(-1)!.isIntersecting && more(table.rows.length),
      { root: end.current!.closest(".body"), rootMargin: `${EARLY}px` },
    );
    watch.observe(end.current!);
    return () => watch.disconnect();
  }, [table, problem]);

  if (!table) return problem ? <Note>{sentence(problem)}</Note> : null;
  return (
    <>
      <Grid table={table} />
      <div ref={end} />
      {problem && <Note>{sentence(problem)}</Note>}
    </>
  );
}

export function Grid({ table: { columns, more_columns, rows } }: { table: Rows }) {
  const kinds = columns.map(({ type }) => kindOf(type));
  return (
    <>
      {more_columns > 0 && <Note>{`${count(more_columns, "more column")} not shown.`}</Note>}
      <table>
        <thead>
          <tr>
            {columns.map(({ name, type }, i) => (
              <th key={i} scope="col" className={kinds[i]!.isNumber ? "number" : ""} title={type}>
                {name}
                <small>{kinds[i]!.word}</small>
              </th>
            ))}
          </tr>
        </thead>
        <tbody>
          {rows.map((row, i) => (
            <tr key={i}>
              {row.map((value, j) => (
                <td key={j} className={kinds[j]!.isNumber ? "number" : ""}>
                  {value === null ? <span className="soft">empty</span> : cellWords(value, columns[j]!)}
                </td>
              ))}
            </tr>
          ))}
        </tbody>
      </table>
    </>
  );
}
