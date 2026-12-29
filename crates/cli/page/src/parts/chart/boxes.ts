// The middle half of many numbers: as a box, a violin or a candle, or only as the line of its median.
// Also an average on the range where the true one could be.

import type { MarkOf, Spread } from "./figure.ts";
import { between, block, dotsPath, short, spot, type Scale } from "./paths.ts";
import type { Box, Shape } from "./plot.ts";
import { round } from "./signs.ts";

const WIDEST = { box: 20, violin: 60, candle: 12, middle: 60, range: 10 };
/** Of the room that each has. */
const SHARE = { box: 0.6, violin: 0.84, candle: 0.62, middle: 0.64, range: 0.6 };
/** Of a candle, so that one can see it if the price stayed the same. */
const FLAT = 1.5;
/** Half as wide as the dot of a range. */
const DOT = 4.5;
/** On a violin: the middle half, and its median. */
const HALF = { is: "whiskers", colour: "var(--colours-amountHigh)", thick: 4 } as const;
const MIDDLE = { is: "far", colour: "var(--colours-onDark)", thick: 6 } as const;

type Style = NonNullable<MarkOf<"boxes">["style"]>;

export const boxWide = (slot: number, style: Style = "box") => Math.max(1, Math.min(WIDEST[style], slot * SHARE[style]));

/** What is framed if somebody chooses it. */
export function frameOf(one: Spread, style: Style | undefined, xOf: Scale, yOf: Scale, slot: number): Box {
  const wide = boxWide(slot, style);
  if (style === "range") {
    const box = between(xOf(one.at) - wide / 2, wide, yOf(one.low), yOf(one.high));
    // Around the dot too.
    return { x: box.x - 3, wide: wide + 6, y: box.y - DOT - 1, high: box.high + 2 * DOT + 2 };
  }
  const [from, to] = style === "violin" ? [one.low, one.high] : [one.from, one.to];
  return between(xOf(one.at) - wide / 2, wide, yOf(from), yOf(to));
}

export function boxShapes(boxes: Spread[], style: Style | undefined, colour: string, xOf: Scale, yOf: Scale, slot: number): Shape[] {
  const wide = boxWide(slot, style);
  const each = (path: (one: Spread, x: number) => string) => boxes.map((one) => path(one, xOf(one.at))).join("");
  const line = (from: (one: Spread) => number, to: (one: Spread) => number) =>
    each((one, x) => (from(one) === to(one) ? "" : `M${short(x)},${short(yOf(from(one)))}V${short(yOf(to(one)))}`));
  const middles = each(({ middle }, x) => `M${short(x - wide / 2)},${short(yOf(middle))}h${short(wide)}`);
  const whiskers = { is: "whiskers", colour, path: line(({ low }) => low, ({ from }) => from) + line(({ to }) => to, ({ high }) => high) } as const;
  switch (style) {
    case "middle": return [{ is: "middles", colour, path: middles }];
    case "range": {
      const ends = each(({ low, high }, x) => (low === high ? "" : [low, high].map((end) => `M${spot(x - wide / 2, yOf(end))}h${short(wide)}`).join("")));
      return [
        { is: "whiskers", colour, path: line(({ low }) => low, ({ high }) => high) + ends },
        { is: "signs", colour, path: boxes.map(({ at, middle }) => round(DOT)({ x: xOf(at), y: yOf(middle) })).join("") },
      ];
    }
    case "candle": return [whiskers, {
      is: "bars", colour,
      path: each(({ from, to }, x) => {
        const box = between(x - wide / 2, wide, yOf(from), yOf(to));
        return block({ ...box, high: Math.max(FLAT, box.high) });
      }),
    }];
    case "violin": {
      const shapes = each(({ curve = [] }, x) => {
        const side = (way: 1 | -1) => curve.map(([value, share]) => spot(x + (way * share * wide) / 2, yOf(value)));
        return curve.length === 0 ? "" : `M${[...side(1), ...side(-1).reverse()].join("L")}Z`;
      });
      return [
        { is: "boxes", colour, path: shapes },
        { is: "line", colour, path: shapes, thick: 1.3 },
        { ...HALF, path: line(({ from }) => from, ({ to }) => to) },
        { ...MIDDLE, path: dotsPath(boxes.map(({ at, middle }) => ({ x: xOf(at), y: yOf(middle) }))) },
      ];
    }
    default: {
      const far = boxes.flatMap(({ at, far }) => far.map((value) => ({ x: xOf(at), y: yOf(value) })));
      return [
        whiskers,
        { is: "boxes", colour, path: each(({ from, to }, x) => block(between(x - wide / 2, wide, yOf(from), yOf(to)))) },
        { is: "middles", colour, path: middles },
        ...(far.length > 0 ? [{ is: "far", colour, path: dotsPath(far) } as const] : []),
      ];
    }
  }
}
