// A picture that says what is under the pointer, or what the arrow keys choose. Until one of them
// comes, it is only a picture.

import { UNSTEADY, useHold } from "../../hold.ts";
import { Sign } from "../Button.tsx";
import { theme } from "../../theme.ts";
import type { Part } from "./closer.ts";
import { memo, useEffect, useLayoutEffect, useMemo, useRef, useState, type Pointed, type Pressed, type ReactNode } from "../../react.ts";
import type { Said } from "./figure.ts";
import type { AskRow, Box, Hit, Label, Plot, Shape, Told } from "./plot.ts";
import { wake, type Awake } from "./pointer.ts";
import { rowsOf } from "./words.ts";

type Props = {
  plot: Plot;
  title: string;
  ask?: AskRow;
  /** Whether only a part of the chart shows. */
  isCloser?: boolean;
  /** Shows only a part of it, or all of it again. */
  onCloser?: (part: Part | null) => void;
};

export function Answering({ plot, title, ask, isCloser = false, onCloser }: Props) {
  const awake = useRef<{ plot: Plot; own: Awake } | null>(null);
  const [over, setAt] = useState<number | null>(null);
  /** The one whose box stays, until somebody closes it. */
  const [kept, keep] = useState<number | null>(null);
  const at = kept ?? over;
  const hold = useHold();
  /** From where to where somebody drags now. */
  const [drag, setDrag] = useState<{ from: number; to: number } | null>(null);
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
  useLayoutEffect(() => () => {
    sleep();
    keep(null);
    setDrag(null);
  }, [plot]);
  const placeOf = (event: { clientX: number; clientY: number }, chart: HTMLElement) => {
    const { left, top, width } = chart.getBoundingClientRect();
    // On the canvas, all of it can be smaller or larger than it was drawn.
    const zoom = width / chart.offsetWidth || 1;
    return [(event.clientX - left) / zoom, (event.clientY - top) / zoom] as const;
  };
  const close = () => {
    keep(null);
    setAt(null);
  };
  const lookAt = (part: Part | null | undefined) => part && onCloser?.(part);
  const look = (event: Pointed<HTMLDivElement>) => {
    const [x, y] = placeOf(event, event.currentTarget);
    cancelAnimationFrame(frame.current);
    frame.current = requestAnimationFrame(() => setAt(own().find(x, y)));
  };
  /** A press keeps the box that is there now, and a drag chooses what to look at. */
  const press = (event: Pointed<HTMLDivElement>) => {
    look(event);
    const { currentTarget: chart, pointerType, clientX, clientY } = event;
    const [from] = placeOf(event, chart);
    let to: number | null = null;
    let isDrag = false;
    hold(event, {
      move: (event) => {
        const [x] = placeOf(event, chart);
        isDrag ||= Math.hypot(event.clientX - clientX, event.clientY - clientY) >= UNSTEADY;
        // With a finger, one moves the page like this.
        if (!plot.partOf || !onCloser || pointerType === "touch" || (to === null && Math.abs(x - from) < UNSTEADY)) return;
        to = Math.max(0, Math.min(plot.right, x));
        sleep();
        keep(null);
        setDrag({ from, to });
      },
      drop: () => {
        if (to !== null) lookAt(plot.partOf?.(from, to));
        // Whoever drags the card of a chart does not mean what is on it.
        else if (onCloser || !isDrag) keep(own().find(...placeOf(event, chart)));
      },
      end: () => setDrag(null),
    });
  };
  const goOn = (event: Pressed) => {
    const last = own().hits.length - 1;
    if (event.key === "Escape" && at !== null) return close();
    if (event.key === "-" && isCloser) return onCloser?.(null);
    if (at !== null && event.key === "Enter") return keep(kept === null ? at : null);
    if (at !== null && event.key === "+") {
      const { x } = own().hits[at]!.at;
      return lookAt(plot.partOf?.(x - plot.right / 4, x + plot.right / 4));
    }
    const next = { ArrowLeft: (at ?? last + 1) - 1, ArrowRight: (at ?? -1) + 1, Home: 0, End: last }[event.key];
    if (next === undefined || last < 0) return;
    event.preventDefault();
    const chosen = Math.max(0, Math.min(last, next));
    setAt(chosen);
    if (kept !== null) keep(chosen);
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
      aria-valuetext={told ? [told.head, ...told.rows.map(({ name, words }) => `${name} ${words}`)].join(", ") : onCloser ? HOW + CLOSER : HOW}
      tabIndex={0}
      onKeyDown={goOn}
      onBlur={sleep}
      onPointerMove={(event) => drag === null && look(event)}
      onPointerDown={press}
      onPointerLeave={sleep}
      onDoubleClick={() => {
        keep(null);
        if (isCloser) onCloser?.(null);
      }}
    >
      <Picture plot={plot} />
      {drag && <Dragged drag={drag} plot={plot} />}
      {hit && told && (
        <>
          <Chosen hit={hit} plot={plot} />
          <Tip told={told} at={hit.at} isBelow={hit.isBelow} width={plot.width} {...(kept !== null && { onClose: close })} />
        </>
      )}
    </div>
  );
}

const HOW = "Use the arrow keys to go through the values. Enter keeps one";
const CLOSER = ", plus looks closer, and minus shows all";

/** What will show when the button comes up. */
const Dragged = ({ drag: { from, to }, plot: { width, height, top, bottom } }: { drag: { from: number; to: number }; plot: Plot }) => (
  <svg className="part-over" width={width} height={height} aria-hidden="true">
    <rect className="part-dragged" x={Math.min(from, to)} y={top} width={Math.abs(to - from)} height={bottom - top} />
    <path className="part-ends" d={`M${from},${top}V${bottom}M${to},${top}V${bottom}`} />
  </svg>
);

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
  const clouds = shapes.filter((shape) => shape.is === "cloud" || shape.is === "field");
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
          {shapes.map((shape, i) => <Window key={i} box={"window" in shape ? shape.window : undefined}><Drawn shape={shape} opacity={opacity} /></Window>)}
        </Window>
        <Labels labels={labels} />
      </svg>
    </>
  );
});

const Labels = ({ labels }: { labels: Label[] }) => labels.map(({ x, y, words, anchor, isClear, isOver, ink, isCalm }, i) => (
  <text key={i} x={x} y={y} textAnchor={anchor} data-clear={isClear} data-over={isOver} style={ink ? { fill: ink } : undefined} data-first={ink !== undefined && !isCalm}>{words}</text>
));

/** Cuts off what is outside of the ends that somebody chose. */
const Window = ({ box, children }: { box: Box | undefined; children: ReactNode }) =>
  box ? <svg className="part-window" x={box.x} y={box.y} width={box.wide} height={box.high} viewBox={`${box.x} ${box.y} ${box.wide} ${box.high}`}>{children}</svg> : children;

function Drawn({ shape, opacity }: { shape: Shape; opacity: number | undefined }): ReactNode {
  switch (shape.is) {
    case "cloud":
    case "field": return null;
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
      const isFilled = is === "bars" || is === "area" || is === "boxes" || is === "signs" || is === "hexagons" || is === "streams";
      const paint = isFilled ? { fill: colour } : is === "bubbles" ? { fill: colour, stroke: colour } : is === "middles" || is === "reaches" || is === "wells" || is === "scales" || is === "upright" ? {} : { stroke: colour };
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

/** Each cell begins at a whole pixel of the screen, or thin lines would show between them. */
function paint(pen: CanvasRenderingContext2D, { across, up, fills }: Extract<Shape, { is: "field" }>, sharp: number, opacity: number) {
  const whole = (at: number) => Math.round(at * sharp) / sharp;
  const [xs, ys] = [across.map(whole), up.map(whole)];
  const rows = up.length - 1;
  pen.save();
  pen.globalAlpha = opacity;
  fills.forEach((fill, i) => {
    const [column, row] = [Math.floor(i / rows), i % rows];
    pen.fillStyle = fill;
    pen.fillRect(xs[column]!, ys[row + 1]!, xs[column + 1]! - xs[column]!, ys[row]! - ys[row + 1]!);
  });
  pen.restore();
}

/** Many points, one over the other, so that one sees where most of them are. */
function Clouds({ clouds, width, height, opacity }: { clouds: Extract<Shape, { is: "cloud" | "field" }>[]; width: number; height: number; opacity: number }) {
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
    const all = clouds.reduce((all, one) => all + (one.is === "cloud" ? one.spots.length : 0), 0);
    pen.globalAlpha = opacity * Math.max(0.08, Math.min(0.7, 0.09 * Math.sqrt((width * height) / all)));
    for (const cloud of clouds) {
      if (cloud.is === "field") {
        paint(pen, cloud, sharp, opacity);
        continue;
      }
      const { spots, colour } = cloud;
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
      {chosen.is === "path" && <path className="part-frame" d={chosen.path} />}
      {chosen.is === "lit" && (
        <>
          <rect className="part-dark" width={width} height={height} />
          {chosen.shapes.map((shape, i) => <Drawn key={i} shape={shape} opacity={undefined} />)}
          <Labels labels={chosen.labels} />
        </>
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

/** What one does in the box does not go to the chart behind it. */
const still = (event: { stopPropagation: () => void }) => event.stopPropagation();
const OWN = { onPointerDown: still, onPointerMove: still, onPointerUp: still, onDoubleClick: still, onKeyDown: still };

/** Between the pointer and the box, in pixels. */
const BESIDE = 14;

/** The values, beside the mark and never on it. */
type TipProps = {
  told: Told;
  at: { x: number; y: number };
  isBelow?: boolean | undefined;
  width: number;
  /** For one that stays: what its cross does. */
  onClose?: () => void;
};

export function Tip({ told: { head, rows }, at, isBelow = false, width, onClose }: TipProps) {
  const box = useRef<HTMLDivElement>(null);
  useLayoutEffect(() => {
    const { offsetWidth: wide, offsetHeight: high } = box.current!;
    const isRight = at.x + BESIDE + wide <= width;
    const x = isRight ? at.x + BESIDE : Math.max(0, at.x - BESIDE - wide);
    box.current!.style.transform = `translate(${Math.round(x)}px, ${Math.round(isBelow ? at.y + BESIDE : Math.max(-30, at.y - high - 8))}px)`;
  });
  return (
    <div ref={box} className="part-tip" data-kept={onClose && true} aria-hidden="true" {...(onClose && OWN)}>
      <b>{head}</b>
      {onClose && <Sign words="Close" sign={theme.signs.close} isLow className="part-tip-close" onClick={onClose} />}
      {rows.map(({ name, words, colour }, i) => (
        <div key={i}>
          <span>{colour && <i style={{ background: colour }} />}{name}</span>
          <span>{words}</span>
        </div>
      ))}
    </div>
  );
}
