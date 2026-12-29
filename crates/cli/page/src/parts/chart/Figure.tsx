// A chart, drawn by ourselves, because the look is ours and a skin changes it later. It is only a
// picture until the pointer or the keyboard comes to it.

import "./chart.css";
import { useLayoutEffect, useMemo, useRef, useState, type CSSProperties, type ReactNode } from "../../react.ts";
import { Named } from "../../Named.tsx";
import { useColours } from "../../wear.ts";
import { Button } from "../Button.tsx";
import { Answering } from "./Answering.tsx";
import { closerTo, within, type Part } from "./closer.ts";
import { amountOn, cssOf } from "./colours.ts";
import type { Amounts as OfAmounts, Chart as OfChart, Figure as Shown, Mark, MarkOf, Said } from "./figure.ts";
import { numberFormat } from "./format.ts";
import { hasLegend, hiddenIn, turned } from "./legend.ts";
import { Large } from "./Large.tsx";
import { Images, Text, type AskImage } from "./Marked.tsx";
import { signOf } from "./network.ts";
import { lengthWords } from "./marked.ts";
import { styled, type Look } from "./look.ts";
import { plotOf, type AskRow, type Plot } from "./plot.ts";
import { Sheet } from "./Sheet.tsx";
import { showing } from "../saving/save.ts";
import { halfOf, paintOf } from "./swarms.ts";
import { threadIs } from "./threads.ts";
import { useWidth } from "./useWidth.ts";
import { numberWords, valueWords } from "./words.ts";

const HEIGHT = 162;
/** On the canvas. */
const LOW = 134;

type Props = {
  figure: Shown;
  title: string;
  /** What somebody wrote below the title. Without it, the figure says what is measured. */
  hasNote: boolean;
  /** How it looks where it is not as usual. */
  look?: Look | null;
  /** Whether other charts have the same look, which can have names that are not in this one. */
  isShared?: boolean;
  /** Gives what else the row of a point has. */
  ask?: AskRow;
  askImage?: AskImage;
  /** For a quick look on the canvas: lower, without the line of values below, and a drag is not for
   * the chart. */
  isSmall?: boolean;
};

export function Figure({ figure: plain, title, hasNote, look = null, isShared = false, ask, askImage, isSmall = false }: Props) {
  useColours();
  const figure = useMemo(() => (look === null ? plain : styled(plain, look, isShared)), [plain, look, isShared]);
  // A large number says itself what it is.
  const isSaid = hasNote || figure.is === "number";
  const about = [...(isSaid ? [] : [figure.about]), ...figure.left_out].filter((words) => words !== "").join(", ");
  const place = useRef<HTMLDivElement>(null);
  useLayoutEffect(() => showing(place.current!, figure), [figure]);
  return (
    <div ref={place} className="part-figure">
      {about !== "" && <p className="soft part-about"><Named text={about} /></p>}
      {figure.is === "nothing" && <p className="soft">{figure.why}</p>}
      {figure.is === "number" && <Large large={figure} about={hasNote ? "" : figure.about} now={figure.now} title={title} />}
      {figure.is === "table" && <Sheet sheet={figure} title={title} />}
      {figure.is === "table" && !isSmall && figure.now.length > 0 && <Now said={figure.now} written={figure.format ? numberFormat(figure.format) : numberWords} />}
      {figure.is === "text" && <Text text={figure} title={title} />}
      {figure.is === "images" && askImage && <Images images={figure} title={title} ask={askImage} />}
      {figure.is === "images" && !isSmall && figure.now.length > 0 && <Now said={figure.now} written={(value) => lengthWords(figure, value)} />}
      {figure.is === "chart" && <Chart chart={figure} now={figure.now} title={title} isSmall={isSmall} {...(ask && { ask })} />}
    </div>
  );
}

function Chart({ chart, now, title, ask, isSmall }: { chart: OfChart; now: Said[]; title: string; ask?: AskRow; isSmall: boolean }) {
  const [place, width] = useWidth();
  const colours = useColours();
  const [left, setLeft] = useState<ReadonlySet<string>>(new Set());
  const hidden = useMemo(() => hiddenIn(chart, left), [chart, left]);
  // Of another chart, such as after a run, all shows again.
  const [closer, setCloser] = useState<{ of: OfChart; part: Part } | null>(null);
  const part = closer?.of === chart ? closer.part : null;
  const near = useMemo(() => (part ? closerTo(chart, part) : chart), [chart, part]);
  const plot = useMemo(() => (width > 0 ? plotOf(near, width, isSmall ? LOW : HEIGHT, hidden) : null), [near, width, hidden, isSmall, colours]);
  const newest = useMemo(() => ((now.length > 0 && part === null) || plot === null || typeof plot === "string" ? now : plot.newest()), [plot, now, part]);
  const { legend = "top", format, amounts } = chart.finish ?? {};
  const written = format ? numberFormat(format) : numberWords;
  return (
    <>
      {plot !== null && typeof plot !== "string" && plot.says && <p className="soft part-about">{plot.says}</p>}
      <div className="part-with-legend" data-legend={legend}>
        {hasLegend(chart) && <Legend chart={chart} hidden={hidden} onTurn={(index) => setLeft(turned(chart, left, index))} />}
        {legend !== "none" && chart.marks.map((mark, i) => "ramp" in mark && mark.ramp && <Amounts key={i} ramp={mark.ramp} own={amounts} written={written} isOpen={mark.is === "hills"} />)}
        {legend !== "none" && chart.marks.some(({ is }) => is === "swarms") && <LowHigh />}
        {legend !== "none" && chart.marks.some(({ is }) => is === "field") && <p className="part-amounts soft">quiet<i />loud</p>}
        {legend !== "none" && plot !== null && typeof plot !== "string" && plot.key && <Key {...plot.key} />}
        <div ref={place} className="part-chart">
          {typeof plot === "string" ? <p className="soft">{plot}</p> : plot && (
            <Answering
              plot={plot}
              title={title}
              isCloser={part !== null}
              {...(!isSmall && { onCloser: (next: Part | null) => setCloser(next && { of: chart, part: within(chart, part, next) }) })}
              {...(ask && { ask })}
            />
          )}
        </div>
      </div>
      {typeof plot !== "string" && !isSmall && (
        <Now said={newest} written={written}>
          {part && <Button kind="text" className="part-all" onClick={() => setCloser(null)}>Show all</Button>}
        </Now>
      )}
    </>
  );
}

/** The values that matter most. */
const Now = ({ said, written, children }: { said: Said[]; written: (value: number) => string; children?: ReactNode }) => (
  <p className="part-now soft">
    {said.map(({ name, value }, i) => (
      <span key={i}>{name === "" ? valueWords(value) : <>{name} <b>{valueWords(value, written)}</b></>}</span>
    ))}
    {children}
  </p>
);

/** What each colour is. A press leaves one out, and the rest gets its room. */
function Legend({ chart: { series, marks, bars = "beside" }, hidden, onTurn }: { chart: OfChart; hidden: ReadonlySet<number>; onTurn: (index: number) => void }) {
  const markOf = (index: number): Mark["is"] | undefined => {
    const mark = marks.find((mark) => "series" in mark && mark.series === index);
    // Areas on each other are as strong as bars.
    return mark?.is === "line" && mark.is_filled && bars !== "beside" ? "bars" : mark?.is;
  };
  const isMoves = marks.some(({ is }) => is === "moves");
  const isLinks = marks.some(({ is }) => is === "links");
  return (
    <ul className="part-legend">
      {series.map((one, i) => {
        const { name, colour, note, is_dashed: own } = one;
        const is = markOf(i);
        const sign = isMoves ? "dots" : isLinks ? signOf(one, i) : is === "threads" ? threadIs(i, own) : is;
        const words = <><i data-is={sign} style={sign === "dashes" ? { color: cssOf(colour) } : { background: cssOf(colour) }} />{name}{note && ` ${note}`}</>;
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

/** What the size and the colour of a point say. */
const LowHigh = () => (
  <p className="part-lowhigh soft">
    low value{[0, 0.25, 0.5, 0.75, 1].map((strength) => {
      const wide = 2 * halfOf(strength);
      return <i key={strength} style={{ width: wide, height: wide, background: paintOf(strength) }} />;
    })}high value
  </p>
);

/** What an arrow or a line of this kind stands for. */
const Key = ({ wide, path, colour, words, isDashed = false }: NonNullable<Plot["key"]>) => (
  <p className="part-key soft">
    <svg width={wide} height={10} aria-hidden="true"><path className={isDashed ? "part-dashes" : "part-line"} d={path} style={{ stroke: colour }} /></svg>
    {words}
  </p>
);

type AmountsProps = { /** Whether something can be less or more than the ends. */ isOpen?: boolean; ramp: NonNullable<MarkOf<"cells">["ramp"]>; own?: OfAmounts; written: (value: number) => string };

/** What the weakest and the strongest colour stand for. */
function Amounts({ ramp, own, written, isOpen = false }: AmountsProps) {
  const { from, to, name } = ramp;
  // A few of them are enough for the eye.
  const isUsual = own === undefined && ramp.middle === undefined;
  const stops = isUsual ? undefined : Array.from({ length: 13 }, (_, i) => amountOn(ramp, own, from + (i / 12) * (to - from)).fill);
  const style = stops && ({ "--ramp": `linear-gradient(90deg, ${stops.join(", ")})` } as CSSProperties);
  return <p className="part-amounts soft">{isOpen && "under "}{written(from)}<i style={style} />{isOpen && "over "}{written(to)} {name}</p>;
}
