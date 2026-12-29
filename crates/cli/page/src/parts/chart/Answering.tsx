// A picture that says what is under the pointer, or what the arrow keys choose. Until one of them
// comes, it is only a picture.

import { memo, useEffect, useLayoutEffect, useMemo, useRef, useState, type Pointed, type Pressed, type ReactNode } from "../../react.ts";
import type { Said } from "./figure.ts";
import type { AskRow, Box, Hit, Plot, Shape, Told } from "./plot.ts";
import { wake, type Awake } from "./pointer.ts";
import { rowsOf } from "./words.ts";

export function Answering({ plot, title, ask }: { plot: Plot; title: string; ask?: AskRow }) {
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
  const others = useOthers(hit, ask);
  const told = useMemo(() => {
    const own = hit?.tell();
    return own && { ...own, rows: [...own.rows, ...others.flatMap((one) => rowsOf(one))] };
  }, [hit, others]);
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

/** So long the pointer has to stay on a point before its row is asked for, in milliseconds. */
const REST = 250;
const NONE: Said[] = [];

/** What else the row of a point has. The page has only what it draws, so this comes from the
 * server, and never while the pointer only passes. */
function useOthers(hit: Hit | undefined, ask: AskRow | undefined): Said[] {
  const [found, setFound] = useState<{ hit: Hit; said: Said[] } | null>(null);
  useEffect(() => {
    if (!hit?.row || !ask) return;
    const { row } = hit;
    const stop = new AbortController();
    // Without an answer, the box says what it said before.
    const rest = setTimeout(() => ask(row, stop.signal).then((said) => stop.signal.aborted || setFound({ hit, said }), () => {}), REST);
    return () => {
      clearTimeout(rest);
      stop.abort();
    };
  }, [hit, ask]);
  return found !== null && found.hit === hit ? found.said : NONE;
}

/** All that does not move. */
const Picture = memo(({ plot }: { plot: Plot }) => {
  const { width, height, right, lines, labels, shapes, window, opacity } = plot;
  const clouds = shapes.filter((shape) => shape.is === "cloud");
  const across = lines.map((y, i) => <line key={i} className="part-across" x1={0} x2={right} y1={y} y2={y} />);
  return (
    <>
      {clouds.length > 0 && (
        <>
          <svg className="part-behind" width={width} height={height} aria-hidden="true">{across}</svg>
          <Clouds clouds={clouds} width={width} height={height} opacity={opacity ?? 1} />
        </>
      )}
      <svg className={clouds.length > 0 ? "part-front" : undefined} width={width} height={height} aria-hidden="true">
        {clouds.length === 0 && across}
        <Window box={window}>
          {shapes.map((shape, i) => <Drawn key={i} shape={shape} opacity={opacity} />)}
        </Window>
        {labels.map(({ x, y, words, anchor, isClear, isOver, ink }, i) => (
          <text key={i} x={x} y={y} textAnchor={anchor} data-clear={isClear} data-over={isOver} style={ink ? { fill: ink } : undefined} data-first={ink !== undefined}>{words}</text>
        ))}
      </svg>
    </>
  );
});

/** Cuts off what is outside of the ends that somebody chose. */
const Window = ({ box, children }: { box: Box | undefined; children: ReactNode }) =>
  box ? <svg className="part-window" x={box.x} y={box.y} width={box.wide} height={box.high} viewBox={`${box.x} ${box.y} ${box.wide} ${box.high}`}>{children}</svg> : children;

function Drawn({ shape, opacity }: { shape: Shape; opacity: number | undefined }): ReactNode {
  switch (shape.is) {
    case "cloud": return null;
    case "rule":
    case "event": return <path className={`part-${shape.is}`} d={shape.path} style={shape.colour ? { stroke: shape.colour } : undefined} />;
    case "zone": return <path className="part-zone" d={shape.path} style={{ fill: shape.colour }} />;
    case "cell": {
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
    default: {
      const { is, path, colour, thick } = shape;
      const isFilled = is === "bars" || is === "area" || is === "boxes" || is === "signs";
      const paint = isFilled ? { fill: colour } : is === "middles" ? {} : { stroke: colour };
      return (
        <>
          {/* Nothing behind a box may shine through it. */}
          {is === "boxes" && <path className="part-ground" d={path} />}
          <path className={`part-${is}`} d={path} style={{ ...paint, ...(thick !== undefined && { strokeWidth: thick }), ...(opacity !== undefined && { opacity }) }} />
        </>
      );
    }
  }
}

/** Half as wide as a point of so many. */
const SMALL = 1.8;

/** Many points, one over the other, so that one sees where most of them are. */
function Clouds({ clouds, width, height, opacity }: { clouds: Extract<Shape, { is: "cloud" }>[]; width: number; height: number; opacity: number }) {
  const place = useRef<HTMLCanvasElement>(null);
  useLayoutEffect(() => {
    const canvas = place.current!;
    const sharp = devicePixelRatio || 1;
    canvas.width = width * sharp;
    canvas.height = height * sharp;
    const pen = canvas.getContext("2d")!;
    const theme = getComputedStyle(canvas);
    pen.scale(sharp, sharp);
    // The less room each has, the more of them have to be on one place to be seen well.
    const all = clouds.reduce((all, { spots }) => all + spots.length, 0);
    pen.globalAlpha = opacity * Math.max(0.08, Math.min(0.7, 0.09 * Math.sqrt((width * height) / all)));
    for (const { spots, colour } of clouds) {
      pen.fillStyle = colour.startsWith("var(") ? theme.getPropertyValue(colour.slice("var(".length, -1)) : colour;
      for (const { x, y } of spots) {
        pen.beginPath();
        pen.arc(x, y, SMALL, 0, 7);
        pen.fill();
      }
    }
  }, [clouds, width, height, opacity]);
  return <canvas ref={place} style={{ width, height }} aria-hidden="true" />;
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
