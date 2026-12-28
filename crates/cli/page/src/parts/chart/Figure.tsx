// A chart, drawn by ourselves, because the look is ours and a skin changes it later. It is only a
// picture until the pointer or the keyboard comes to it.

import "./chart.css";
import { useMemo, useState } from "../../react.ts";
import { Answering } from "./Answering.tsx";
import { hueOf } from "./colours.ts";
import type { Chart as OfChart, Figure as Shown, Mark, MarkOf, Said } from "./figure.ts";
import { Large } from "./Large.tsx";
import { plotOf } from "./plot.ts";
import { useWidth } from "./useWidth.ts";
import { numberWords, valueWords } from "./words.ts";

const HEIGHT = 162;

type Props = {
  figure: Shown;
  title: string;
  /** What somebody wrote below the title. Without it, the figure says what is measured. */
  hasNote: boolean;
};

export function Figure({ figure, title, hasNote }: Props) {
  // A large number says itself what it is.
  const isSaid = hasNote || figure.is === "number";
  const about = [...(isSaid ? [] : [figure.about]), ...figure.left_out].filter((words) => words !== "").join(", ");
  return (
    <div className="part-figure">
      {about !== "" && <p className="soft part-about">{about}</p>}
      {figure.is === "nothing" && <p className="soft">{figure.why}</p>}
      {figure.is === "number" && <Large large={figure} about={hasNote ? "" : figure.about} now={figure.now} title={title} />}
      {figure.is === "chart" && <Chart chart={figure} now={figure.now} title={title} />}
    </div>
  );
}

function Chart({ chart, now, title }: { chart: OfChart; now: Said[]; title: string }) {
  const [place, width] = useWidth();
  const [hidden, setHidden] = useState<ReadonlySet<number>>(new Set());
  const plot = useMemo(() => (width > 0 ? plotOf(chart, width, HEIGHT, hidden) : null), [chart, width, hidden]);
  const turn = (index: number) => {
    const next = new Set(hidden);
    if (!next.delete(index)) next.add(index);
    // An empty chart says nothing.
    if (next.size < chart.series.length) setHidden(next);
  };
  const newest = useMemo(() => (now.length > 0 || plot === null || typeof plot === "string" ? now : plot.newest()), [plot, now]);
  return (
    <>
      {chart.series.length > 1 && <Legend chart={chart} hidden={hidden} onTurn={turn} />}
      {chart.marks.map((mark, i) => mark.is === "cells" && mark.ramp && <Amounts key={i} ramp={mark.ramp} />)}
      <div ref={place} className="part-chart">
        {typeof plot === "string" ? <p className="soft">{plot}</p> : plot && <Answering plot={plot} title={title} />}
      </div>
      {typeof plot !== "string" && (
        <p className="part-now soft">
          {newest.map(({ name, value }, i) => (
            <span key={i}>{name === "" ? valueWords(value) : <>{name} <b>{valueWords(value)}</b></>}</span>
          ))}
        </p>
      )}
    </>
  );
}

/** What each colour is. A press leaves one out, and the rest gets its room. */
function Legend({ chart: { series, marks }, hidden, onTurn }: { chart: OfChart; hidden: ReadonlySet<number>; onTurn: (index: number) => void }) {
  const markOf = (index: number): Mark["is"] | undefined => marks.find((mark) => "series" in mark && mark.series === index)?.is;
  return (
    <ul className="part-legend">
      {series.map(({ name, colour }, i) => {
        const is = markOf(i);
        const words = <><i data-is={is} style={{ background: hueOf[colour] }} />{name}</>;
        return (
          <li key={i}>
            {is === undefined ? <span>{words}</span> : (
              <button type="button" aria-pressed={!hidden.has(i)} onClick={() => onTurn(i)}>{words}</button>
            )}
          </li>
        );
      })}
    </ul>
  );
}

/** What the weakest and the strongest colour stand for. */
const Amounts = ({ ramp: { from, to, name } }: { ramp: NonNullable<MarkOf<"cells">["ramp"]> }) => (
  <p className="part-amounts soft">{numberWords(from)}<i />{numberWords(to)} {name}</p>
);
