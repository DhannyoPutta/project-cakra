// What stands above a table and in its first line: the search, the filters, and the order.

import "./sift.css";
import { useServer } from "../at.ts";
import { useLoad } from "../load.ts";
import { Popup } from "../Popup.tsx";
import { useEffect, useRef, type ReactNode } from "../react.ts";
import type { Asks, Values } from "../server.ts";
import { Sign } from "../Sign.tsx";
import { large } from "../state.ts";
import { theme } from "../theme.ts";
import { sentence } from "./Panel.tsx";
import {
  endOf, filterWords, sizeWords, toggled, valueWords, wayOf, withFilter, type Column, type Filter, type Sift, type Title,
} from "./sift.ts";
import type { Rows } from "./Table.tsx";
import type { Before } from "./useSift.ts";

type BarProps = {
  title: Title;
  /** Nobody searches one row. */
  canSift: boolean;
  sift: Sift;
  table: Rows;
  isSlow: boolean;
  onChange: (sift: Sift, typed?: boolean) => void;
  onStop: () => void;
};

/** What the table is, and the search and the filters. */
export function SiftBar({ title: { name, from }, canSift, sift, table, isSlow, onChange, onStop }: BarProps) {
  const search = useRef<HTMLInputElement>(null);
  const { solid, line } = theme.icons.table;
  return (
    <div className="sift-bar">
      <svg className="of-table" viewBox="0 0 14 14" aria-hidden="true">
        <path className="solid" d={solid} />
        <path className="line" d={line} />
      </svg>
      <div className="called">
        <h3 title={name}>{name}</h3>
        {from && <span className="soft" title={from}>{from}</span>}
      </div>
      {canSift && (
        <input
          ref={search}
          type="search"
          className="field"
          aria-label="Search all columns"
          placeholder="Search all columns"
          value={sift.search}
          onChange={({ target }) => onChange({ ...sift, search: target.value }, true)}
        />
      )}
      {sift.filters.length > 0 && (
        <ul className="chips" aria-label="Filters">
          {sift.filters.map((filter) => (
            <li key={filter.column}>
              <span title={filterWords(filter)}>{filterWords(filter)}</span>
              <Sign
                words={`Remove the filter of ${filter.column}`}
                shape={theme.signs.close}
                onClick={() => {
                  // The button goes away.
                  search.current!.focus();
                  onChange({ ...sift, filters: sift.filters.filter((one) => one !== filter) });
                }}
              />
            </li>
          ))}
        </ul>
      )}
      <span className="many soft" role="status">{isSlow ? "Reading all rows…" : sizeWords(sift, table)}</span>
      {isSlow && <button type="button" className="link" onClick={onStop}>Stop</button>}
    </div>
  );
}

type AskProps = Before & {
  /** What the table is called. */
  name: string;
  onLeave: () => void;
};

/** What somebody wants to do with a table, before all of it is read. */
export const AskFirst = ({ asks, deed, go, name, onLeave }: AskProps) => (
  <div className="sift-ask" role="group" aria-label="Before the whole table is read">
    <p>
      {deed.words} {deed.column !== undefined && <><b>{deed.column}</b> </>}reads all of <span className="code">{name}</span>:{" "}
      {asks.grade === null
        ? <span className="tone-note">nobody knows how heavy that is</span>
        : <><span className={`tone-${asks.grade}`}>{large(asks.words)}</span>, {asks.work}</>}.
    </p>
    <button type="button" className="go" onClick={go}>{deed.button}</button>
    <button type="button" className="quiet" onClick={onLeave}>Leave it</button>
  </div>
);

/** One column that somebody wants to filter, and where its button is. */
export type Opened = { column: Column; x: number; y: number; opener: HTMLElement };

type FilterProps = Opened & {
  step: string;
  result: string;
  version: string;
  filters: Filter[];
  knows: boolean;
  onChange: (filters: Filter[], typed?: boolean) => void;
  onAsk: (asks: Asks) => void;
  onKnow: () => void;
  onClose: () => void;
};

export function FilterOf({ column, step, result, version, filters, knows, onChange, onAsk, onKnow, ...popup }: FilterProps) {
  const own = filters.find((filter) => filter.column === column.name) ?? { column: column.name, type: column.type };
  const change = (filter: Filter, typed?: boolean) => onChange(withFilter(filters, filter), typed);
  const way = wayOf(column);
  const place = useRef<HTMLDivElement>(null);
  useEffect(() => {
    place.current!.querySelector<HTMLInputElement>(".field")?.focus();
  }, []);
  return (
    <Popup title={`Filter ${column.name}`} {...popup}>
      <div ref={place} className="filter-of">
        {way === "values" ? (
          <OfValues own={own} step={step} about={{ result, column: column.name, knows }} version={version} onChange={change} onAsk={onAsk} onKnow={onKnow} />
        ) : (
          <div className="ends">
            {([["from", "From"], ["to", "Up to"]] as const).map(([end, words]) => {
              const text = own[end] ?? "";
              return (
                <Line key={end} words={words}>
                  <input
                    className="field"
                    aria-label={words}
                    aria-invalid={text.trim() !== "" && endOf(text, way) === null}
                    placeholder={way === "day" ? "such as 2026-03-31" : "any"}
                    value={text}
                    onChange={({ target }) => change({ ...own, [end]: target.value }, true)}
                  />
                </Line>
              );
            })}
          </div>
        )}
        {filters.includes(own as Filter) && (
          <div className="last">
            <button type="button" onClick={() => {
              popup.opener.focus();
              change({ column: column.name, type: column.type });
              popup.onClose();
            }}>
              Remove this filter
            </button>
          </div>
        )}
      </div>
    </Popup>
  );
}

const Line = ({ words, children }: { words: string; children: ReactNode }) => (
  <label><span>{words}</span>{children}</label>
);

type OfValuesProps = {
  own: Filter;
  step: string;
  about: { result: string; column: string; knows: boolean };
  version: string;
  onChange: (filter: Filter, typed?: boolean) => void;
  onAsk: (asks: Asks) => void;
  onKnow: () => void;
};

function OfValues({ own, step, about, version, onChange, onAsk, onKnow }: OfValuesProps) {
  const server = useServer();
  const { value, problem } = useLoad<{ values: Values }>(`${about.column} ${version}`, async (signal) => {
    const found = await server.values(step, about, signal);
    if ("values" in found) {
      onKnow();
      return found;
    }
    onAsk(found.asks);
    return new Promise(() => {});
  });
  if (problem) return <p className="soft">{sentence(problem)}</p>;
  if (!value) return <p className="soft">Looking at its values…</p>;
  if (value.values === null) {
    return (
      <div className="ends">
        <Line words="Has">
          <input
            className="field"
            aria-label="Text that it has"
            placeholder="part of the text"
            value={own.has ?? ""}
            onChange={({ target }) => onChange({ ...own, has: target.value }, true)}
          />
        </Line>
      </div>
    );
  }
  const all = value.values.map(([one]) => one);
  return (
    <div className="values-of">
      <label>
        <input
          type="checkbox"
          checked={own.among === undefined}
          // Some are ticked, and some are not.
          ref={(box) => {
            if (box) box.indeterminate = own.among !== undefined && own.among.length > 0;
          }}
          onChange={() => onChange(own.among === undefined ? { ...own, among: [] } : { column: own.column, type: own.type })}
        />
        <span>All</span>
      </label>
      {value.values.map(([one, many]) => (
        <label key={one === null ? "empty" : `is ${one}`}>
          <input
            type="checkbox"
            checked={own.among === undefined || own.among.includes(one)}
            onChange={() => {
              const among = toggled(all, own.among, one);
              onChange(among ? { ...own, among } : { column: own.column, type: own.type });
            }}
          />
          <span className={one === null || one.trim() === "" ? "soft" : ""}>{valueWords(one)}</span>
          <span className="soft">{many.toLocaleString("en")}</span>
        </label>
      ))}
    </div>
  );
}
