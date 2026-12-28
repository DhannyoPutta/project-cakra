// One large number: what it is, how it changed, how it got there, and how far it is to a goal.

import { useMemo } from "../../react.ts";
import { Answering } from "./Answering.tsx";
import type { Large as Shown, Said } from "./figure.ts";
import { numberFormat } from "./format.ts";
import type { Plot } from "./plot.ts";
import { goalOf, trailOf } from "./trail.ts";
import { useWidth } from "./useWidth.ts";
import { numberWords, percentWords, valueWords } from "./words.ts";

type Props = { large: Shown; about: string; now: Said[]; title: string };

export function Large({ large, about, now, title }: Props) {
  const { value, change, line, goal, format } = large;
  const written = format ? numberFormat(format) : numberWords;
  const number = typeof value === "number" ? value : 0;
  const what = [about, ...now.map(({ value }) => valueWords(value))].filter((words) => words !== "").join(", ");
  return (
    <>
      <p className="part-large soft">
        {goal !== null
          ? <><b>{percentWords((number / goal) * 100)}</b> of {written(goal)}{about && ` ${about}`}</>
          : <><b>{valueWords(value, written)}</b> {what}</>}
      </p>
      {change && (
        <p className="soft">
          {change.is_more === null
            ? "The same as "
            : <><span className="part-change">{change.is_more ? "▲" : "▼"}</span> {valueWords(change.by, written)} {change.is_more ? "more" : "less"} than </>}
          {valueWords(change.on)}
        </p>
      )}
      {goal !== null && <Small of={large} title={title} draw={(width) => goalOf(number, goal, about || title, width, written)} />}
      {line && <Small of={large} title={title} draw={(width) => trailOf(line, about || title, width, written)} />}
    </>
  );
}

/** A small picture below the number, as wide as there is room. */
function Small({ of, title, draw }: { of: Shown; title: string; draw: (width: number) => Plot | null }) {
  const [place, width] = useWidth();
  const plot = useMemo(() => (width === 0 ? null : draw(width)), [width, of, title]);
  return <div ref={place} className="part-small">{plot && <Answering plot={plot} title={title} />}</div>;
}
