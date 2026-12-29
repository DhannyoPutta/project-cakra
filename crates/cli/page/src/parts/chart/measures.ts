// Lines over an image with how long they are, and a bar that shows how long something is there.
// Knows nothing of the page.

import type { Images, Measured } from "./figure.ts";
import { cutTo, wideOf } from "./letters.ts";
import { isOn, spot } from "./paths.ts";
import type { Box } from "./plot.ts";
import { numberWords, write } from "./words.ts";

/** Half of the short line at each end. */
const END = 5.5;
const TAG = { high: 20, beside: 5 };
/** Between a line and its number, if there is no room on it. */
const ASIDE = 7;
/** So much of a line has to be seen beside a number on it. */
const SEEN = 16;
/** The bar with its words: how long it is at most, as a part of the image, and the room around it. */
const BAR = { most: 0.24, beside: 9, high: 34, edge: 6, least: 70 };

export type Drawn = {
  line: Measured;
  path: string;
  /** Its number, or nothing where others stand already. The pointer still says it. */
  tag: { box: Box; words: string } | null;
};
export type Bar = { box: Box; words: string; from: number; to: number; y: number };

/** `wide` is the image on the page, and `size` its own pixels. */
export function measuresOf(lines: Measured[], measure: Images["measure"], wide: number, size: { wide: number; high: number }): { all: Drawn[]; bar: Bar | null } {
  const zoom = wide / size.wide;
  const high = size.high * zoom;
  const bar = measure ? barOf(measure, zoom, wide, high) : null;
  const taken: Box[] = bar ? [bar.box] : [];
  const all = lines.map((line): Drawn => {
    const [x1, y1, x2, y2] = [line.x1, line.y1, line.x2, line.y2].map((one) => one * zoom) as [number, number, number, number];
    const long = Math.hypot(x2 - x1, y2 - y1) || 1;
    // Across the line, for its ends.
    const [a, b] = [-(y2 - y1) / long, (x2 - x1) / long];
    const end = (x: number, y: number) => `M${spot(x - a * END, y - b * END)}L${spot(x + a * END, y + b * END)}`;
    const words = tagWords(line.value);
    // Strong letters are a little wider than those that were measured.
    const own = { wide: wideOf(words) * 1.1 + 2 * TAG.beside, high: TAG.high };
    const aside = (Math.abs(a) * own.wide + Math.abs(b) * own.high) / 2 + ASIDE;
    const box = (long > own.wide + SEEN ? [0, -aside, aside] : [-aside, aside, 0])
      .map((far): Box => ({ ...own, x: (x1 + x2) / 2 + a * far - own.wide / 2, y: (y1 + y2) / 2 + b * far - own.high / 2 }))
      .find((box) => box.x >= 0 && box.y >= 0 && box.x + box.wide <= wide && box.y + box.high <= high && !taken.some((other) => isOn(box, other)));
    if (box) taken.push(box);
    return { line, path: `M${spot(x1, y1)}L${spot(x2, y2)}${end(x1, y1)}${end(x2, y2)}`, tag: box ? { box, words } : null };
  });
  return { all, bar };
}

/** With as many digits as one can compare at a look. */
const tagWords = (value: number) => (value >= 100 && value < 1e6 ? write(value, { maximumFractionDigits: 0 }) : write(value, { maximumSignificantDigits: 3, notation: value >= 1e6 ? "compact" : "standard" }));

/** As long as a round number, in the lower right corner. */
function barOf({ each, unit }: NonNullable<Images["measure"]>, zoom: number, wide: number, high: number): Bar | null {
  if (wide < BAR.least || high < BAR.high + 2 * BAR.edge) return null;
  const most = (wide * BAR.most * each) / zoom;
  const ten = 10 ** Math.floor(Math.log10(most));
  const value = [5, 2, 1].map((one) => one * ten).find((one) => one <= most) ?? ten;
  const long = (value / each) * zoom;
  const words = cutTo(`${numberWords(value)} ${unit}`, wide / 2);
  const own = Math.max(long, wideOf(words)) + 2 * BAR.beside;
  const box = { x: wide - own - BAR.edge, y: high - BAR.high - BAR.edge, wide: own, high: BAR.high };
  const middle = box.x + own / 2;
  return Number.isFinite(long) ? { box, words, from: middle - long / 2, to: middle + long / 2, y: box.y + BAR.high - 8 } : null;
}
