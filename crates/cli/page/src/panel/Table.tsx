// The rows of a table. More come before one has scrolled to the end.

import { showIn, useEffect, useRef, useState } from "../react.ts";
import { Sign } from "../Sign.tsx";
import { count, type Result } from "../state.ts";
import { theme } from "../theme.ts";
import { cellWords, kindOf } from "./kinds.ts";
import { Note, sentence, versionOf, type Seen } from "./Panel.tsx";
import { filtering, isNothing, isPart, nextSort, NOTHING, type Column, type Sift, type Sort } from "./sift.ts";
import { AskFirst, FilterOf, SiftBar, type Opened } from "./Sifting.tsx";
import { useSift } from "./useSift.ts";

export type Rows = {
  columns: Column[];
  more_columns: number;
  rows: (string | null)[][];
  has_more: boolean;
  /** Of the whole table, if somebody counted. */
  all_rows?: number | null;
  /** Of these, as many as fit the filters. */
  fits?: number | null;
};

/** So many pixels before the end, the next rows are fetched. */
const EARLY = 300;

export function Table({ step, result }: { step: Seen; result: Result }) {
  const { sift, table, problem, before, isSlow, change, more, stop, knows, know, askFirst } = useSift(step, result);
  const [open, setOpen] = useState<Opened | null>(null);
  const place = useRef<HTMLDivElement>(null);
  const end = useRef<HTMLDivElement>(null);
  const next = useRef(more);
  // It could lie above the question.
  useEffect(() => {
    if (before) setOpen(null);
  }, [before]);
  // Of a step, the file is the one with its code.
  const name = (step.kind === "data" && step.file?.split(/[\\/]/).at(-1)) || step.name;
  next.current = more;
  useEffect(() => {
    if (!table?.has_more || problem) return;
    // The panel scrolls, and this looks for the end of the table in it.
    const watch = new IntersectionObserver(
      // Several can come at once after a quick scroll, and only the last one is how it is now.
      (seen) => seen.at(-1)!.isIntersecting && next.current(),
      { root: end.current!.closest(".body"), rootMargin: `${EARLY}px` },
    );
    watch.observe(end.current!);
    return () => watch.disconnect();
  }, [table, problem]);

  if (!table) {
    if (!problem && !before) return null;
    // Such as after a column went away that it was sorted by.
    return (
      <>
        {before && <AskFirst {...before} name={name} onLeave={() => change(NOTHING)} />}
        {problem && <Trouble problem={problem} sift={sift} onClear={() => change(NOTHING)} />}
      </>
    );
  }
  // Nobody sorts one row.
  const canSift = !isNothing(sift) || table.rows.length > 1;
  const heads: Heads = {
    sort: sift.sort,
    filtered: new Set(sift.filters.map(({ column }) => column)),
    open: open?.column.name ?? null,
    onSort: (column) => change({ ...sift, sort: nextSort(sift.sort, column) }),
    onFilter: (column, opener) => {
      if (open?.column.name === column.name) return setOpen(null);
      const [from, own] = [opener.closest(".panel")!, opener].map((one) => one.getBoundingClientRect());
      setOpen({ column, opener, x: own!.x - from!.x - 20, y: own!.bottom - from!.y + 4 });
    },
  };
  const panel = place.current?.closest(".panel");
  return (
    <div ref={place} className="sifted">
      {canSift && <SiftBar sift={sift} table={table} isSlow={isSlow} onChange={change} onStop={stop} />}
      {before && <AskFirst {...before} name={name} onLeave={stop} />}
      {problem && <Trouble problem={problem} sift={sift} onClear={() => change(NOTHING)} />}
      <Grid table={table} heads={canSift ? heads : undefined} />
      {table.rows.length === 0 && <Note>{isPart(sift) ? "No row fits." : "No rows."}</Note>}
      <div ref={end} />
      {open && panel && showIn(panel, (
        <FilterOf
          key={open.column.name}
          {...open}
          step={step.name}
          result={result.name}
          version={versionOf(step)}
          filters={sift.filters}
          knows={knows()}
          onChange={(filters, typed) => change({ ...sift, filters }, typed)}
          onAsk={(asks) => {
            setOpen(null);
            askFirst({
              asks,
              deed: filtering(open.column.name),
              go: () => {
                know();
                askFirst(null);
                setOpen(open);
              },
            });
          }}
          onKnow={know}
          onClose={() => setOpen(null)}
        />
      ), "filter")}
    </div>
  );
}

const Trouble = ({ problem, sift, onClear }: { problem: string; sift: Sift; onClear: () => void }) => (
  <div className="sift-trouble">
    <Note>
      {sentence(problem)}{" "}
      {!isNothing(sift) && <button type="button" className="link" onClick={onClear}>Show the table as it is</button>}
    </Note>
  </div>
);

/** What can be done with the columns. */
type Heads = {
  sort: Sort | null;
  filtered: ReadonlySet<string>;
  open: string | null;
  onSort: (column: string) => void;
  onFilter: (column: Column, opener: HTMLElement) => void;
};

export function Grid({ table: { columns, more_columns, rows }, heads }: { table: Rows; heads?: Heads }) {
  const kinds = columns.map(({ type }) => kindOf(type));
  return (
    <>
      {more_columns > 0 && <Note>{`${count(more_columns, "more column")} not shown.`}</Note>}
      <table>
        <thead>
          <tr>
            {columns.map(({ name, type }, i) => (
              <th
                key={i}
                scope="col"
                className={kinds[i]!.isNumber ? "number" : ""}
                title={type}
                aria-sort={heads?.sort?.column === name ? (heads.sort.down ? "descending" : "ascending") : undefined}
              >
                {heads ? <Head column={{ name, type }} heads={heads} /> : name}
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

function Head({ column, heads }: { column: Column; heads: Heads }) {
  const { name } = column;
  const isSorted = heads.sort?.column === name;
  return (
    <div className="column">
      <button type="button" className="order" title={`Sort by ${name}`} onClick={() => heads.onSort(name)}>
        {name}
        <i aria-hidden="true">{isSorted && (heads.sort!.down ? "↓" : "↑")}</i>
      </button>
      <Sign
        className={heads.filtered.has(name) ? "is-on" : ""}
        words={`Filter ${name}`}
        shape={theme.signs.filter}
        isOpen={heads.open === name}
        onClick={({ currentTarget }) => heads.onFilter(column, currentTarget)}
      />
    </div>
  );
}
