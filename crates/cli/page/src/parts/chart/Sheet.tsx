// A table to read. It is a real table of the page, so that a screen reader can go through it. A cell
// can also be a bar, a small histogram or a colour, and says more when the pointer or an arrow key
// comes to it.

import "./sheet.css";
import { memo, useLayoutEffect, useMemo, useRef, useState, type Pointed, type Pressed, type ReactNode } from "../../react.ts";
import { Tip } from "./Answering.tsx";
import type { Bin, Sheet as Shown, SheetCell } from "./figure.ts";
import { most } from "./paths.ts";
import type { Box } from "./plot.ts";
import { keyOf, keysOf, paintsOf, tellOf, writtenIn, type Key } from "./sheet.ts";
import { valueWords } from "./words.ts";

export function Sheet({ sheet, title }: { sheet: Shown; title: string }) {
  const place = useRef<HTMLDivElement>(null);
  const [chosen, setChosen] = useState<{ key: Key; box: Box; wide: number } | null>(null);
  const forget = () => setChosen(null);
  useLayoutEffect(() => forget, [sheet]);
  const choose = (key: Key | undefined, isKeyboard: boolean) => {
    if (key === chosen?.key) return;
    const own = key && place.current!.querySelector(`[data-at="${key}"]`);
    if (!own) return forget();
    // Never while a pointer is there, because the table would move away under it.
    if (isKeyboard) own.scrollIntoView({ block: "nearest", inline: "nearest" });
    const [all, { left, top, width, height }] = [place.current!.getBoundingClientRect(), own.getBoundingClientRect()];
    setChosen({ key, wide: all.width, box: { x: left - all.left, y: top - all.top, wide: width, high: height } });
  };
  const look = ({ target }: Pointed<HTMLDivElement>) => choose((target as Element).closest<HTMLElement>("[data-at]")?.dataset.at, false);
  const goOn = (event: Pressed) => {
    if (event.key === "Escape" && chosen) return forget();
    const keys = keysOf(sheet);
    const at = chosen ? keys.indexOf(chosen.key) : null;
    const last = keys.length - 1;
    const next = { ArrowLeft: (at ?? last + 1) - 1, ArrowRight: (at ?? -1) + 1, Home: 0, End: last }[event.key];
    if (next === undefined || last < 0) return;
    event.preventDefault();
    choose(keys[Math.max(0, Math.min(last, next))], true);
  };
  const told = useMemo(() => chosen && tellOf(sheet, chosen.key), [sheet, chosen]);
  return (
    <div ref={place} className="part-sheet" onPointerMove={look} onPointerDown={look} onPointerLeave={forget}>
      <div className="part-scroll" role="group" aria-label={`Table: ${title}`} tabIndex={0} onKeyDown={goOn} onBlur={forget} onScroll={forget}>
        <Table sheet={sheet} title={title} />
      </div>
      <p className="unseen" role="status">{told && [told.head, ...told.rows.map(({ name, words }) => `${name} ${words}`)].join(", ")}</p>
      {chosen && told && (
        <>
          <span className="part-chosen" style={{ left: chosen.box.x, top: chosen.box.y, width: chosen.box.wide, height: chosen.box.high }} />
          <Tip told={told} at={{ x: chosen.box.x + chosen.box.wide / 2, y: chosen.box.y }} width={chosen.wide} />
        </>
      )}
    </div>
  );
}

/** What has more letters than this can go on below. */
const LONGEST = 14;
const isLong = (words: string) => words.length > LONGEST;

const Table = memo(({ sheet, title }: { sheet: Shown; title: string }) => {
  const { heads, rows } = sheet;
  const paintOf = paintsOf(sheet);
  const isTinted = rows.some(({ cells }) => cells.some(({ is }) => is === "amount"));
  return (
    <table className="part-table" aria-label={title} data-tinted={isTinted}>
      {heads.some(({ name }) => name !== "") && (
        <thead>
          <tr>
            {heads.map(({ name, is_number }, i) => (name === ""
              ? <td key={i} />
              : <th key={i} scope="col" data-number={is_number} data-long={isLong(name)}>{name}</th>))}
          </tr>
        </thead>
      )}
      <tbody>
        {rows.map(({ name, kind, cells }, row) => (
          <tr key={row} data-kind={kind}>
            <th scope="row" data-long={isLong(name)}>{name}</th>
            {cells.map((cell, at) => {
              const paint = cell.is === "amount" ? paintOf(cell) : undefined;
              return (
                <td
                  key={at}
                  data-is={cell.is}
                  data-number={heads[at + 1]?.is_number}
                  data-long={cell.is === "value" && isLong(valueWords(cell.value, writtenIn(sheet)))}
                  data-weight={cell.is === "value" ? cell.weight : undefined}
                  data-at={cell.said ? keyOf(row, at) : undefined}
                  style={paint && { background: paint.fill, color: paint.ink }}
                >
                  <Inside cell={cell} at={keyOf(row, at)} written={writtenIn(sheet)} />
                </td>
              );
            })}
          </tr>
        ))}
      </tbody>
    </table>
  );
});

function Inside({ cell, at, written }: { cell: SheetCell; at: Key; written: (value: number) => string }): ReactNode {
  switch (cell.is) {
    case "none": return null;
    case "empty": return <span className="soft">empty</span>;
    case "value": return valueWords(cell.value, written);
    case "amount": return written(cell.value);
    case "bar": return <i style={{ marginLeft: `${cell.from * 100}%`, width: `${(cell.to - cell.from) * 100}%` }} />;
    case "bins": return <Bins bins={cell.bins} at={at} />;
  }
}

const WIDE = 96;
const HIGH = 22;

/** A small histogram. The arrow keys say each of its bars. */
function Bins({ bins, at }: { bins: Bin[]; at: Key }) {
  const slot = WIDE / Math.max(bins.length, 7);
  const highest = most(bins.map(({ value }) => value)) || 1;
  return (
    <svg width={WIDE} height={HIGH} role="img" aria-label="A small histogram">
      {bins.map(({ value }, i) => {
        // Also one row among thousands can be seen.
        const high = value === 0 ? 0 : Math.max(1, (value / highest) * HIGH);
        return (
          <g key={i} data-at={`${at}-${i}`}>
            <rect className="part-reach" x={i * slot} width={slot} height={HIGH} />
            <rect x={i * slot} y={HIGH - high} width={slot - 1} height={high} />
          </g>
        );
      })}
    </svg>
  );
}
