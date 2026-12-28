// A chart, drawn by ourselves, because the look is ours and a skin changes it later. It is only a
// picture until the pointer or the keyboard comes to it.

import "./chart.css";
import { memo, useLayoutEffect, useMemo, useRef, useState, type Pointed, type Pressed, type ReactNode } from "../../react.ts";
import { hueOf } from "./colours.ts";
import type { Chart as OfChart, Figure as Shown, Mark, Said } from "./figure.ts";
import { plotOf, type Hit, type Plot, type Shape, type Told } from "./plot.ts";
import { wake, type Awake } from "./pointer.ts";
import { valueWords } from "./words.ts";

const HEIGHT = 162;

type Props = {
  figure: Shown;
  title: string;
  /** What somebody wrote below the title. Without it, the figure says what is measured. */
  hasNote: boolean;
};

export function Figure({ figure, title, hasNote }: Props) {
  const about = [...(hasNote ? [] : [figure.about]), ...figure.left_out].filter((words) => words !== "").join(", ");
  return (
    <div className="part-figure">
      {about !== "" && <p className="soft part-about">{about}</p>}
      {figure.is === "nothing" ? <p className="soft">{figure.why}</p> : <Chart chart={figure} now={figure.now} title={title} />}
    </div>
  );
}

function Chart({ chart, now, title }: { chart: OfChart; now: Said[]; title: string }) {
  const place = useRef<HTMLDivElement>(null);
  const [width, setWidth] = useState(0);
  const [hidden, setHidden] = useState<ReadonlySet<number>>(new Set());
  useLayoutEffect(() => {
    const measure = () => setWidth(Math.floor(place.current!.clientWidth));
    measure();
    const watch = new ResizeObserver(measure);
    watch.observe(place.current!);
    return () => watch.disconnect();
  }, []);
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

/** A chart that says what is under the pointer, or what the arrow keys choose. */
function Answering({ plot, title }: { plot: Plot; title: string }) {
  const awake = useRef<{ plot: Plot; own: Awake } | null>(null);
  const [at, setAt] = useState<number | null>(null);
  const frame = useRef(0);
  const own = (): Awake => {
    if (awake.current?.plot !== plot) awake.current = { plot, own: wake(plot) };
    return awake.current!.own;
  };
  const sleep = () => {
    cancelAnimationFrame(frame.current);
    frame.current = 0;
    awake.current = null;
    setAt(null);
  };
  useLayoutEffect(() => sleep, [plot]);
  const look = (event: Pointed<HTMLDivElement>) => {
    const { left, top } = event.currentTarget.getBoundingClientRect();
    const [x, y] = [event.clientX - left, event.clientY - top];
    cancelAnimationFrame(frame.current);
    frame.current = requestAnimationFrame(() => setAt(own().find(x, y)));
  };
  const goOn = (event: Pressed) => {
    const last = own().hits.length - 1;
    if (event.key === "Escape" && at !== null) return setAt(null);
    const next = { ArrowLeft: (at ?? last + 1) - 1, ArrowRight: (at ?? -1) + 1, Home: 0, End: last }[event.key];
    if (next === undefined || last < 0) return;
    event.preventDefault();
    setAt(Math.max(0, Math.min(last, next)));
  };
  const hit = at === null ? undefined : own().hits[at];
  const told = useMemo(() => hit?.tell(), [hit]);
  return (
    <div
      className="part-answers"
      role="slider"
      aria-label={`Chart: ${title}`}
      aria-valuemin={0}
      aria-valuemax={hit ? own().hits.length - 1 : 0}
      aria-valuenow={at ?? 0}
      aria-valuetext={told ? [told.head, ...told.rows.map(({ name, words }) => `${name} ${words}`)].join(", ") : "Use the arrow keys to go through the values"}
      tabIndex={0}
      onKeyDown={goOn}
      onBlur={sleep}
      onPointerMove={look}
      onPointerDown={look}
      onPointerLeave={sleep}
    >
      <Picture plot={plot} />
      {hit && told && <><Chosen hit={hit} plot={plot} /><Tip told={told} at={hit.at} width={plot.width} /></>}
    </div>
  );
}

/** All that does not move. */
const Picture = memo(({ plot: { width, height, right, lines, labels, shapes } }: { plot: Plot }) => (
  <svg width={width} height={height} aria-hidden="true">
    {lines.map((y, i) => <line key={i} className="part-across" x1={0} x2={right} y1={y} y2={y} />)}
    {shapes.map((shape, i) => <Drawn key={i} shape={shape} />)}
    {labels.map(({ x, y, words, anchor, isClear }, i) => (
      <text key={i} x={x} y={y} textAnchor={anchor} data-clear={isClear}>{words}</text>
    ))}
  </svg>
));

function Drawn({ shape }: { shape: Shape }): ReactNode {
  if (shape.is === "cell") {
    const { box: { x, y, wide, high }, fill, ink, words } = shape;
    return (
      <g style={{ fill: ink }}>
        <rect className="part-cell" x={x} y={y} width={wide} height={high} style={{ fill }} />
        {words.map((words, i, { length }) => (
          <text key={i} x={x + wide / 2} y={y + high / 2 + 4.5 + (i - (length - 1) / 2) * 15} textAnchor="middle" data-first={i === 0 && length > 1}>
            {words}
          </text>
        ))}
      </g>
    );
  }
  if (shape.is === "rule") return <path className="part-rule" d={shape.path} />;
  const { is, path, colour } = shape;
  const isLine = is === "line" || is === "dots";
  return <path className={`part-${is}`} d={path} style={isLine ? { stroke: colour } : { fill: colour }} />;
}

/** The chosen one again, on a layer of its own. */
function Chosen({ hit: { chosen, at }, plot: { width, height, top, bottom } }: { hit: Hit; plot: Plot }) {
  return (
    <svg className="part-over" width={width} height={height} aria-hidden="true">
      {chosen.is === "box" && (
        <rect className="part-frame" x={chosen.box.x} y={chosen.box.y} width={chosen.box.wide} height={Math.max(1, chosen.box.high)} />
      )}
      {chosen.is === "dot" && <circle cx={at.x} cy={at.y} r={5} style={{ fill: chosen.colour }} />}
      {chosen.is === "place" && (
        <>
          <line className="part-pointer" x1={at.x} x2={at.x} y1={top} y2={bottom} />
          {chosen.spots.map(({ x, y, colour }, i) => <circle key={i} cx={x} cy={y} r={4} style={{ fill: colour }} />)}
        </>
      )}
    </svg>
  );
}

/** Between the pointer and the box, in pixels. */
const BESIDE = 14;

/** The values, beside the mark and never on it. */
function Tip({ told: { head, rows }, at, width }: { told: Told; at: { x: number; y: number }; width: number }) {
  const box = useRef<HTMLDivElement>(null);
  useLayoutEffect(() => {
    const { offsetWidth: wide, offsetHeight: high } = box.current!;
    const isRight = at.x + BESIDE + wide <= width;
    const x = isRight ? at.x + BESIDE : Math.max(0, at.x - BESIDE - wide);
    box.current!.style.transform = `translate(${Math.round(x)}px, ${Math.round(Math.max(-30, at.y - high - 8))}px)`;
  });
  return (
    <div ref={box} className="part-tip" aria-hidden="true">
      <b>{head}</b>
      {rows.map(({ name, words, colour }, i) => (
        <div key={i}>
          <span>{colour && <i style={{ background: colour }} />}{name}</span>
          <span>{words}</span>
        </div>
      ))}
    </div>
  );
}
