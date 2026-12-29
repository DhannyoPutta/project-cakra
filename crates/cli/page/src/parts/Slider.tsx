// A number that is quicker to show than to type: one handle on a line, or two for a range. Each
// handle is a field of the browser, so the keyboard and screen readers work as everywhere.

import "./slider.css";
import type { CSSProperties, Pointed } from "../react.ts";

type Both = {
  /** What is chosen here. */
  words: string;
  from: number;
  to: number;
  step?: number;
  /** How a value is written beside it, such as with `%`. */
  say?: (value: number) => string;
  isOff?: boolean;
  /** Only for where it stands and how wide it is. */
  className?: string;
};

const shareOf = (value: number, { from, to }: Pick<Both, "from" | "to">) => (to > from ? Math.max(0, Math.min(1, (value - from) / (to - from))) : 0);

type HandleProps = Both & { value: number; onSlide: (value: number) => void; isAbove?: boolean };

const Handle = ({ words, value, from, to, step = 1, say = String, isOff, isAbove, onSlide }: HandleProps) => (
  <input
    type="range"
    aria-label={words}
    aria-valuetext={say(value)}
    data-above={isAbove || undefined}
    {...{ value, step }}
    min={from}
    max={to}
    disabled={isOff}
    onChange={({ target }) => onSlide(target.valueAsNumber)}
  />
);

/** Which part of the line has the colour. */
const filled = (start: number, end: number) => ({ "--start": start, "--end": end }) as CSSProperties;

export function Slider({ className = "", ...both }: Both & { value: number; onSlide: (value: number) => void }) {
  const { value, say = String } = both;
  return (
    <span className={`part-slider ${className}`} data-off={both.isOff || undefined}>
      <span className="part-way" style={filled(0, shareOf(value, both))}><Handle {...both} /></span>
      <span className="part-slid">{say(value)}</span>
    </span>
  );
}

export type Ends = { from: number; to: number };

/** Two handles that never go past each other. */
export function Range({ className = "", value, onSlide, ...both }: Both & { value: Ends; onSlide: (value: Ends) => void }) {
  const { words, from, to, step = 1, say = String, isOff } = both;
  const [start, end] = [shareOf(value.from, both), shareOf(value.to, both)];
  const setFrom = (one: number) => onSlide({ ...value, from: Math.min(one, value.to) });
  const setTo = (one: number) => onSlide({ ...value, to: Math.max(one, value.from) });
  /** A press on the line itself brings the nearer handle. On a handle, the browser does it. */
  const press = (event: Pointed<HTMLElement>) => {
    if (isOff || event.button !== 0 || event.target !== event.currentTarget) return;
    const line = event.currentTarget;
    const { left, width } = line.getBoundingClientRect();
    // The middle of a handle goes from half of its width to as much before the end.
    const handle = parseFloat(getComputedStyle(line).getPropertyValue("--handle"));
    const share = Math.max(0, Math.min(1, (event.clientX - left - handle / 2) / (width - handle)));
    // Without the dust of adding steps such as 0.1.
    const one = Number(Math.min(to, from + Math.round((share * (to - from)) / step) * step).toPrecision(12));
    const isFirst = share < start || (share < end && share - start < end - share);
    (isFirst ? setFrom : setTo)(one);
    event.preventDefault();
    line.querySelectorAll("input")[isFirst ? 0 : 1]!.focus();
  };
  return (
    <span className={`part-slider ${className}`} role="group" aria-label={words} data-off={isOff || undefined}>
      <span className="part-way" data-two style={filled(start, end)} onPointerDown={press}>
        {/* Where both are at the end, only the first one can still go somewhere. */}
        <Handle {...both} words={`${words}, from`} value={value.from} isAbove={start > 0.5} onSlide={setFrom} />
        <Handle {...both} words={`${words}, to`} value={value.to} onSlide={setTo} />
      </span>
      <span className="part-slid">{say(value.from)} to {say(value.to)}</span>
    </span>
  );
}
