// A table to read. It is a real table of the page, so that a screen reader can go through it. A cell
// can also be a bar, a small histogram or a colour, and says more when the pointer or an arrow key
// comes to it.

import "./sheet.css";
import { memo, type ReactNode } from "../../react.ts";
import { useColours } from "../../wear.ts";
import type { Bin, Sheet as Shown, SheetCell } from "./figure.ts";
import { most } from "./paths.ts";
import { Pointing } from "./Pointing.tsx";
import { keyOf, keysOf, paintsOf, tellOf, writtenIn, type Key } from "./sheet.ts";
import { valueWords } from "./words.ts";

export const Sheet = ({ sheet, title }: { sheet: Shown; title: string }) => (
  <Pointing of={sheet} words={`Table: ${title}`} keys={() => keysOf(sheet)} tell={(key) => tellOf(sheet, key)}>
    <Table sheet={sheet} title={title} />
  </Pointing>
);

/** What has more letters than this can go on below. */
const LONGEST = 14;
const isLong = (words: string) => words.length > LONGEST;

const Table = memo(({ sheet, title }: { sheet: Shown; title: string }) => {
  useColours();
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
