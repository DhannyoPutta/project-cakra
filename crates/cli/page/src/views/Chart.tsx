// A chart, drawn by ourselves, because the look is ours and a skin changes it later.

import "./chart.css";
import { useLayoutEffect, useMemo, useRef, useState, type Pressed } from "../react.ts";
import { nearest, plotOf, type Mark, type Plot, type Series } from "./chart.ts";

const HEIGHT = 128;

export function Chart({ series, title }: { series: Series[]; title: string }) {
  const place = useRef<HTMLDivElement>(null);
  const [width, setWidth] = useState(0);
  useLayoutEffect(() => {
    const measure = () => setWidth(Math.floor(place.current!.clientWidth));
    measure();
    const watch = new ResizeObserver(measure);
    watch.observe(place.current!);
    return () => watch.disconnect();
  }, []);
  const plot = useMemo(() => (width > 0 ? plotOf(series, width, HEIGHT) : null), [series, width]);
  return (
    <div ref={place} className="chart">
      {typeof plot === "string" ? <p className="soft">{plot}</p> : plot && <Drawing plot={plot} title={title} />}
      {series.length > 1 && typeof plot !== "string" && (
        <ul className="which small soft">
          {series.map(({ name, colour, way }, i) => (
            <li key={i}><i data-way={way} style={{ background: colour }} />{name}</li>
          ))}
        </ul>
      )}
    </div>
  );
}

function Drawing({ plot, title }: { plot: Plot; title: string }) {
  const { width, height, right, bottom, ticks, marks, places, below } = plot;
  /** Where the pointer is. Without it, the newest shows. */
  const [at, setAt] = useState<number | null>(null);
  const last = places.length - 1;
  const chosen = places[Math.min(at ?? last, last)]!;
  const said = [chosen.words, ...chosen.values.map(({ name, words }) => `${name} ${words}`)].join(", ");
  const goOn = (event: Pressed) => {
    const now = at ?? last;
    const next = { ArrowLeft: now - 1, ArrowRight: now + 1, Home: 0, End: last }[event.key];
    if (next === undefined) return;
    event.preventDefault();
    setAt(Math.max(0, Math.min(last, next)));
  };
  return (
    <>
      <svg
        width={width}
        height={height}
        role="slider"
        aria-label={`Chart: ${title}`}
        aria-valuemin={0}
        aria-valuemax={last}
        aria-valuenow={places.indexOf(chosen)}
        aria-valuetext={said}
        tabIndex={0}
        onKeyDown={goOn}
        onBlur={() => setAt(null)}
        onPointerMove={(event) => setAt(nearest(places, event.clientX - event.currentTarget.getBoundingClientRect().left))}
        onPointerLeave={() => setAt(null)}
      >
        {ticks.map(({ y, words }, i) => (
          <g key={i}>
            <line className="across" x1={4} x2={right} y1={y} y2={y} />
            <text x={width} y={y + 4} textAnchor="end">{words}</text>
          </g>
        ))}
        {marks.map((mark, i) => <Drawn key={i} mark={mark} />)}
        {at !== null && (
          <>
            <line className="pointer" x1={chosen.x} x2={chosen.x} y1={ticks.at(-1)!.y} y2={bottom} />
            {chosen.values.flatMap(({ colour, spots }, i) =>
              spots.map(({ x, y }, j) => <circle key={`${i} ${j}`} cx={x} cy={y} r={4} style={{ fill: colour }} />),
            )}
          </>
        )}
        {below.map(({ x, words, anchor }, i) => (
          <text key={i} x={x} y={height - 4} textAnchor={anchor}>{words}</text>
        ))}
      </svg>
      <p className="now small soft">
        <span>{chosen.words}</span>
        {chosen.values.map(({ name, words }, i) => <span key={i}>{name} <b>{words}</b></span>)}
      </p>
    </>
  );
}

function Drawn({ mark: { is, path, colour } }: { mark: Mark }) {
  const isLine = is === "line" || is === "points";
  const names = { line: "a-line", points: "dots", area: "wash", bars: undefined };
  return <path className={names[is]} d={path} style={isLine ? { stroke: colour } : { fill: colour }} />;
}
