// A chart between two scales: one from left to right, and one with numbers that goes up.

import { acrossOf, belowOf, placed, upOf, WIDEST_BAR, wordsAt } from "./axes.ts";
import { circleHit, circleNames, circlesOf, circleShapes } from "./bubbles.ts";
import { numberAt, type Part } from "./closer.ts";
import { cssOf, inkOn } from "./colours.ts";
import type { Axis, Chart, Mark, MarkOf, Point, Sign, Spread } from "./figure.ts";
import { numberFormat, type Written } from "./format.ts";
import { heightOf, hexagonHit, hexagonShapes, middleOf as roundOf, ofAll, widthOf } from "./hexagons.ts";
import { areaPath, between, block, dotsPath, least, linePath, most, short, type Scale } from "./paths.ts";
import { LETTER, NOTHING, REACH, type Box, type Hit, type Label, type Plot, type Shape, type Spot, type Told } from "./plot.ts";
import { isHollow, signPath } from "./signs.ts";
import { countWords, numberWords, placeWords, rowsOf, valueWords } from "./words.ts";

/** For the numbers on the right, and the words below. */
const RIGHT = 38;
const BELOW = 22;
const TOP = 10;
/** The same with the name of a line above everything. */
const TOP_NAMED = 24;
/** With its value on it. */
const WIDEST_SAYING = 34;
/** Between the words below and the name of that axis. */
const LINE = 18;
const WIDEST_BOX = 20;
/** Of an axis, in letters, to have room beside the chart. */
const LONGEST_NAME = 12;
/** A line with dashes that is one of the data, and not only a help. */
const OWN_DASHES = 1.8;
/** Outside of every chart. */
const FAR = 1e6;
/** Of more points, single ones cannot be told apart, and a canvas is quicker. */
const MOST_DOTS = 1000;

const NOTHING_BETWEEN = "There is nothing between these two ends.";

type Layer = MarkOf<"line" | "bars" | "dots" | "area">;
/** One bar of a series, and the ends of it as numbers. */
type Bar = { at: number; from: number; to: number };

export function scaledOf(chart: Chart, width: number, height: number): Plot | string {
  const { across, up, series, marks } = chart;
  const finish = chart.finish ?? {};
  const ends = across.is === "words" ? { from: null, to: null } : across;
  const isIn = (at: number) => at >= (ends.from ?? -Infinity) && at <= (ends.to ?? Infinity);
  const layers = marks.filter((mark): mark is Layer => "points" in mark);
  const bins = marks.flatMap((mark) => (mark.is === "bins" ? mark.bins : []));
  const boxes = marks.flatMap((mark) => (mark.is === "boxes" ? mark.boxes : []));
  const rules = marks.filter((mark) => mark.is === "rule");
  const zones = marks.filter((mark) => mark.is === "zone");
  const notes = marks.filter((mark) => mark.is === "note");
  const bars = layers.filter((mark) => mark.is === "bars");
  // These have a size, and all of it has to be inside.
  const circles = circlesOf(marks.filter((mark) => mark.is === "bubbles"));
  const hives = marks.filter((mark) => mark.is === "hexagons");
  const sized = [...circles, ...hives.flatMap(({ hexagons }) => hexagons)];
  const stand = bars.length > 0 ? (chart.bars ?? "beside") : "beside";
  const standing = standingOf(bars, stand);
  const values = [
    ...layers.flatMap((mark) => (mark.is === "bars" ? [] : (mark.points as (number | null)[][]).flatMap(([at, ...all]) => (isIn(at!) ? all : [])))).filter((one) => one !== null),
    ...standing.flat().flatMap(({ from, to }) => [from, to]),
    ...bins.map(({ value }) => value),
    ...sized.filter(({ at }) => isIn(at)).map(({ value }) => value),
    ...boxes.flatMap(({ low, high, far }) => [low, high, ...far]),
  ];
  // Somebody can have chosen a part without anything in it.
  if (values.length === 0) return (ends.from ?? ends.to ?? null) === null ? NOTHING : NOTHING_BETWEEN;
  // A bar says how much by how long it is, so it begins at nothing.
  if (bins.length > 0 || bars.length > 0) values.push(0);
  const [lowest, highest] = [least(values), most(values)];
  // So near to nothing that one expects to see it.
  if (boxes.length > 0 && lowest > 0 && lowest < highest / 3) values.push(0);
  values.push(...rules.flatMap(({ is_upright, at }) => (is_upright ? [] : [at])));
  values.push(...zones.flatMap(({ is_upright, from, to }) => (is_upright ? [] : [from, to].filter((at) => at !== null))));
  values.push(...notes.map(({ up }) => up));
  const isShare = stand === "shares";
  const { ticks, words: plain, from: lowEnd, to: highEnd } = upOf(up, values, isShare, bins.length > 0 || bars.length > 0);
  const inPercent = (axis: Axis, words: string) => (chart.is_percent && !axis.format ? `${words}%` : words);
  const words = plain.map((one) => inPercent(up, one));
  // A short name stands between the numbers, and a long one above them.
  const isShort = up.name !== null && up.name.length <= LONGEST_NAME;
  const beside = isShort && up.is_named ? [...words, up.name!] : words;
  const right = width - Math.max(RIGHT, ...beside.map((word) => word.length * LETTER + 8));
  const isAbove = (up.name !== null && !isShort) || notes.length > 0 || rules.some(({ is_upright, name }) => is_upright && name !== "");
  const top = isAbove ? TOP_NAMED : TOP;
  const bottom = height - BELOW - (across.is_named ? LINE : 0);
  const place = (from: number, to: number) => placed(up.is === "number" && up.is_log, lowEnd, highEnd, from, to);
  const plainly = place(bottom, top);
  const isCut = [across, up].some((axis) => axis.is !== "words" && (axis.from ?? axis.to ?? null) !== null);
  const spans = isCut ? [] : [
    ...circles.map(({ value, r }) => [plainly(value) + r, plainly(value) - r]),
    ...hives.flatMap(({ hexagons, high }) => hexagons.map((one) => heightOf(one, high).map(plainly))),
  ] as [number, number][];
  const yOf = place(least([bottom, ...spans.map(([low]) => 2 * bottom - low)]), most([top, ...spans.map(([, high]) => 2 * top - high)]));
  /** What has an area ends where the chart ends. */
  const yIn = (value: number) => Math.max(top, Math.min(bottom, yOf(value)));
  const written = writtenIn(chart, isShare);
  /** Of a share, which is written in percent itself. */
  const amount = isShare ? numberWords : written;

  const ats = [...new Set([
    ...layers.flatMap(({ points }) => (points as number[][]).map(([at]) => at!)),
    ...boxes.map(({ at }) => at),
    ...sized.map(({ at }) => at),
  ])].filter(isIn).sort((a, b) => a - b);
  if (ats.length === 0 && bins.length === 0) return NOTHING_BETWEEN;
  const columns = stand === "beside" ? bars.length : 1;
  // Alone, one would become as wide as the chart.
  const edges = isCut || ats.length === 1 ? [] : hives.flatMap(({ hexagons, wide }) => hexagons.flatMap((one) => widthOf(one, wide)));
  const { xOf, slot, from, to } = acrossOf(across, [...ats, ...edges], right, bars, columns, bins, Math.max(3, ...circles.map(({ r }) => r + 1)));
  // A whole number is in the middle of its own bar, and not where that begins.
  const middleOf = (at: number) => xOf(at + (across.is === "number" && across.is_whole && bins.length > 0 ? 0.5 : 0));
  const [widest, share] = finish.values ? [WIDEST_SAYING, 0.88] : [WIDEST_BAR, 0.62];
  const thick = Math.max(1, Math.min(widest, (slot * share) / Math.max(1, columns)));
  const paintOf = (index: number, at?: number) => finish.tints?.get(at ?? -1) ?? series[index]!.colour;
  const colourOf = (index: number, at?: number) => cssOf(paintOf(index, at));

  const barBox = ({ at, from, to }: Bar, own: number): Box => {
    const box = between(
      xOf(at) + (columns > 1 ? own - columns / 2 : -0.5) * thick,
      columns > 1 ? Math.max(1, thick - 1) : thick,
      yIn(from), yIn(to),
    );
    // A thin line between two that stand on each other.
    return stand !== "beside" && box.high > 2 ? { ...box, high: box.high - 1 } : box;
  };
  const spotsOf = (points: Point[]): Spot[] => points.flatMap(([at, value]) => (value === null ? [] : [{ x: xOf(at), y: yOf(value) }]));
  /** One shape for each colour. */
  const inColours = <T extends { at: number }>(index: number, all: T[], pathOf: (one: T) => string) =>
    [...Map.groupBy(all.filter(({ at }) => isIn(at)), ({ at }) => colourOf(index, at))]
      .map(([colour, own]) => ({ colour, path: own.map(pathOf).join("") }));
  const isCloud = layers.reduce((all, { is, points }) => all + (is === "dots" ? points.length : 0), 0) > MOST_DOTS;

  const signs = (sign: Sign, points: Point[], colour: string): Shape => ({
    is: isHollow(sign) ? "hollow" : "signs", colour, path: signPath(sign, spotsOf(points.filter(([at]) => isIn(at)))),
  });
  const zoneBox = ({ is_upright, from, to }: MarkOf<"zone">): Box => {
    const [one, other] = is_upright
      ? [from === null ? 0 : middleOf(from), to === null ? right : middleOf(to)]
      : [from === null ? bottom : yIn(from), to === null ? top : yIn(to)];
    return is_upright ? { ...between(0, 0, top, bottom), x: Math.min(one, other), wide: Math.abs(other - one) } : between(0, right, one, other);
  };

  // Behind everything the wide ones, and on top what is thin.
  const order: Mark["is"][] = ["zone", "hexagons", "area", "bins", "bars", "boxes", "dots", "line", "rule"];
  const drawn = order.flatMap((is) => marks.filter((mark) => mark.is === is)).flatMap((mark): Shape[] => {
    if (mark.is === "rule") {
      return [{ is: mark.is_event ? "event" : "rule", path: rulePath(mark, middleOf, yOf, right, bottom), ...(mark.colour && { colour: cssOf(mark.colour) }) }];
    }
    if (mark.is === "zone") return [{ is: "zone", colour: cssOf(mark.colour), path: block(zoneBox(mark), 0) }];
    if (mark.is === "cells" || mark.is === "lengths" || mark.is === "reaches" || mark.is === "pairs" || mark.is === "bubbles" || mark.is === "note") return [];
    if (mark.is === "hexagons") return hexagonShapes(mark, finish.amounts, xOf, yOf);
    const colour = colourOf(mark.series);
    switch (mark.is) {
      case "bins": return [{ is: "bars", colour, path: mark.bins.map((bin) => block(binBox(bin, xOf, yIn))).join("") }];
      case "area": return [{ is: "area", colour, path: areaPath(mark.points, xOf, yOf) }];
      case "line": {
        const { sign, is_dashed } = series[mark.series]!;
        const is = mark.is_dashed || is_dashed ? "dashes" : "line";
        // One that only helps to read the others stays thin.
        const thick = mark.is_guide ? undefined : finish.thick ?? (is_dashed ? OWN_DASHES : undefined);
        const line = { is, colour, path: linePath(mark.points, xOf, yOf), ...(thick !== undefined && { thick }) } as const;
        return sign === undefined || mark.is_guide ? [line] : [line, signs(sign, mark.points, colour)];
      }
      case "dots": return [isCloud
        ? { is: "cloud", colour, spots: spotsOf(mark.points).filter(({ x, y }) => x >= 0 && x <= right && y >= top - 1 && y <= bottom + 1) }
        : signs(series[mark.series]!.sign ?? "dot", mark.points, colour)];
      case "boxes": return [...Map.groupBy(mark.boxes.filter(({ at }) => isIn(at)), ({ at }) => colourOf(mark.series, at))]
        .flatMap(([colour, own]) => boxShapes(own, colour, xOf, yOf, boxWide(slot)));
      case "bars": {
        const own = bars.indexOf(mark);
        return inColours(mark.series, standing[own]!, (bar) => block(barBox(bar, own))).map((one) => ({ is: "bars", ...one }));
      }
    }
  });

  const round = { xOf, yOf, paintOf };
  const shapes = [...circleShapes(circles, round), ...drawn];

  // With ends that somebody chose, some of it can be outside.
  const window = isCut ? { x: 0, y: top - 1, wide: right, high: bottom - top + 2 } : undefined;
  const answers = chart.answers ?? (sized.length > 0 || (layers.length > 0 && layers.every(({ is }) => is === "dots")) ? "nearest" : "place");
  const placeAt = wordsAt(across, ats);
  const placeOf = (at: number, isFull: boolean) => inPercent(across, placeAt(at, isFull));
  const headOf = (words: string) => (across.is === "number" && across.name ? `${across.name} ${words}` : words);
  // What only helps to read the others has nothing to say itself.
  const saying = layers.filter((mark) => !(mark.is === "line" && mark.is_guide));
  /** What each series has at each place, with the number of the point. */
  const known = () => saying.map(({ points }) =>
    Map.groupBy((points as [number, ...(number | null)[]][]).map((point, i) => ({ point, i })), ({ point: [at] }) => at));
  const nearestTo = (x: number) => ats.reduce((best, at) => (Math.abs(xOf(at) - x) < Math.abs(xOf(best) - x) ? at : best), ats[0]!);
  const happened = Map.groupBy(rules.filter(({ is_event, name }) => is_event && name !== ""), ({ at }) => nearestTo(xOf(at)));
  const tell = (at: number, all: ReturnType<typeof known>): Told => {
    const together = bars.reduce((sum, { points }) => sum + (points.find(([place]) => place === at)?.[1] ?? 0), 0);
    const rows = saying.flatMap((mark, i): Told["rows"] => {
      const own = all[i]!.get(at);
      if (!own) return [];
      const { name } = series[mark.series]!;
      const colour = colourOf(mark.series, at);
      const value = own[0]!.point[1] ?? null;
      if (isShare && mark.is === "bars" && value !== null) {
        return [{ name, colour, words: valueWords({ count: value, all: together, of: "all", is_amount: true }, amount) }];
      }
      const words = manyWords(own.map(({ point: [, ...all] }) => all), mark.is === "area", written);
      const count = "rows" in mark ? mark.rows?.[own[0]!.i] : undefined;
      if (count === undefined) return [{ name, colour, words }];
      if (saying.length > 1) return [{ name, colour, words: `${words} (${countWords(count, "row")})` }];
      return [{ name, colour, words }, { name: "Rows", words: numberWords(count) }];
    });
    if (stand === "stacked" && bars.length > 1) rows.push({ name: "Together", words: written(together) });
    for (const { name } of happened.get(at) ?? []) rows.push({ name: "Event", words: name });
    return { head: headOf(placeOf(at, true)), rows };
  };

  const hits = (): Hit[] => {
    if (bins.length > 0) {
      return bins.filter(({ from, to }) => to > (ends.from ?? -Infinity) && from < (ends.to ?? Infinity)).map((bin) => {
        const box = binBox(bin, xOf, yIn);
        return {
          area: { x: xOf(bin.from), y: top, wide: xOf(bin.to) - xOf(bin.from), high: bottom - top },
          at: { x: box.x + box.wide / 2, y: box.y },
          chosen: { is: "box", box },
          tell: () => ({ head: headOf(rangeWords(bin, across, placeOf)), rows: bin.said.flatMap((one) => rowsOf(one)) }),
        };
      });
    }
    const strip = (i: number): Box => {
      const x = xOf(ats[i]!);
      const left = i === 0 ? -FAR : (xOf(ats[i - 1]!) + x) / 2;
      const end = i === ats.length - 1 ? FAR : (xOf(ats[i + 1]!) + x) / 2;
      return { x: left, y: -FAR, wide: end - left, high: 2 * FAR };
    };
    if (boxes.length > 0) {
      return boxes.filter(({ at }) => isIn(at)).map((one): Hit => {
        const wide = boxWide(slot);
        const box = between(xOf(one.at) - wide / 2, wide, yIn(one.from), yIn(one.to));
        return {
          area: strip(ats.indexOf(one.at)),
          at: { x: box.x + wide / 2, y: box.y },
          chosen: { is: "box", box },
          tell: () => ({ head: headOf(placeOf(one.at, true)), rows: one.said.flatMap((said) => rowsOf(said, written)) }),
        };
      });
    }
    if (answers === "nearest") {
      const all = [
        ...singles(saying, { headOf, placeOf, xOf, yOf, across, nameOf: (index) => series[index]!.name, colourOf, written }),
        ...sizes(),
      ].sort((a, b) => a.at.x - b.at.x);
      const [first, last] = [xOf(from) - 0.5, xOf(to) + 0.5];
      return window ? all.filter(({ at: { x, y } }) => x >= first && x <= last && y >= top - 1 && y <= bottom + 1) : all;
    }
    const all = known();
    return ats.map((at, i): Hit => {
      const x = xOf(at);
      const spots = saying.flatMap(({ is, series: index }, j) => {
        const own = is === "bars" ? [] : (all[j]!.get(at) ?? []).flatMap(({ point: [, ...values] }) => values);
        return own.flatMap((value) => (value === null || yOf(value) !== yIn(value) ? [] : [{ x, y: yOf(value), colour: colourOf(index) }]));
      });
      const highest = least([bottom, ...spots.map(({ y }) => y), ...(bars.length > 0 ? [(top + bottom) / 2] : [])]);
      return { area: strip(i), at: { x, y: highest }, chosen: { is: "place", spots }, tell: () => tell(at, all) };
    });
  };

  /** Each circle and each hexagon. */
  const sizes = (): Hit[] => [
    ...circles.map((one) => circleHit(one, round, () => {
      const { at, value, size, sizeName, name, series: index } = one;
      const rows = [{ name: series[index]!.name, words: written(value) }, { name: sizeName, words: numberWords(size) }];
      const where = placeOf(at, true);
      return name === "" ? { head: headOf(where), rows } : { head: name, rows: [{ name: across.name ?? "", words: where }, ...rows] };
    })),
    ...hives.flatMap((mark) => mark.hexagons.map((one) => hexagonHit(one, mark, xOf, yOf, () => ({
      head: headOf(placeOf(roundOf(one.at, mark.wide), true)),
      rows: [{ name: mark.name, words: written(roundOf(one.value, mark.high)) }, ...rowsOf(ofAll(one.rows, mark.all))],
    })))),
  ];

  /** The value of each bar, on it if there is room, or else above it. */
  const valueLabels = (): Label[] => {
    const one = (box: Box, value: number, paint: string, isBelow: boolean): Label[] => {
      const words = written(value);
      if (words.length * LETTER > Math.max(box.wide, slot / Math.max(1, columns)) - 2) return [];
      const x = box.x + box.wide / 2;
      const isOn = box.high >= 18 && words.length * LETTER <= box.wide + 2;
      if (isOn) return [{ x, y: (stand === "beside" ? (isBelow ? box.y + box.high - 7 : box.y + 14) : box.y + box.high / 2 + 4.5), words, anchor: "middle", ink: inkOn(paint) }];
      // Between two that stand on each other, there is no place above.
      return stand === "beside" ? [{ x, y: isBelow ? box.y - 5 : box.y + box.high + 14, words, anchor: "middle", isClear: true }] : [];
    };
    return [
      ...bars.flatMap((mark, own) => standing[own]!.filter(({ at }) => isIn(at)).flatMap((bar) =>
        one(barBox(bar, own), isShare ? (bar.to - bar.from) / 100 : bar.to - bar.from, paintOf(mark.series, bar.at), bar.to >= bar.from))),
      ...marks.flatMap((mark) => (mark.is === "bins"
        ? mark.bins.filter(({ value }) => value > 0).flatMap((bin) => one({ ...binBox(bin, xOf, yIn) }, bin.value, paintOf(mark.series), true))
        : [])),
    ];
  };

  const partOf = (one: number, other: number): Part | null => {
    const [left, end] = [Math.max(0, Math.min(one, other)), Math.min(right, Math.max(one, other))];
    const isBetween = (x: number) => x >= left && x <= end;
    const inside = ats.filter((at) => isBetween(xOf(at)));
    const picked = bins.filter(({ from, to }) => isBetween((xOf(from) + xOf(to)) / 2));
    const [first, last] = bins.length > 0
      ? [picked[0]?.from, picked.at(-1)?.to]
      // A single point has room around it. Between bars or on a line, only what has a value counts.
      : answers === "nearest" && across.is !== "words" && inside.length > 0
        ? [numberAt(xOf, left, from, to), numberAt(xOf, end, from, to)]
        : [inside[0], inside.at(-1)];
    if (first === undefined || last === undefined || (first === last && across.is !== "words")) return null;
    const isAll = bins.length > 0 ? picked.length === bins.length : inside.length === ats.length;
    return isAll ? null : { from: first, to: last, up: { from: lowEnd, to: highEnd, ticks } };
  };

  const labels: Label[] = [
    ...ticks.map((tick, i): Label => ({ x: width, y: yOf(tick) + 4.5, words: words[i]!, anchor: "end" })),
    ...(up.name ? [{ x: width, y: isShort ? Math.min(top + 26, (yOf(ticks.at(-1)!) + yOf(ticks.at(-2) ?? lowEnd)) / 2 + 4.5) : 12, words: up.name, anchor: "end" } as Label] : []),
    ...belowOf(across, ats, { from, to, slot, right, y: bottom + BELOW - 4 }, middleOf, placeOf),
    ...(across.is_named && across.name ? [{ x: right / 2, y: height - 4, words: across.name, anchor: "middle" } as Label] : []),
    ...zones.flatMap((zone): Label[] => {
      const { x, y } = zoneBox(zone);
      return zone.name === "" ? [] : [{ x: x + 6, y: y + 14, words: zone.name, anchor: "start" }];
    }),
    ...(finish.values ? valueLabels() : []),
    ...circleNames(circles, round, { x: 0, y: 0, wide: right, high: bottom }),
    ...ruleLabels(rules.filter(({ is_upright, at }) => (is_upright ? isIn(at) : at >= lowEnd && at <= highEnd)), across, middleOf, yOf, right),
    ...notes.filter(({ at }) => isIn(at)).map(({ at, up, text }): Label => {
      const half = (text.length * LETTER) / 2;
      return { x: Math.max(half, Math.min(right - half, middleOf(at))), y: yIn(up) - 7, words: text, anchor: "middle", isClear: true, isOver: true };
    }),
  ];
  return {
    width, height, right, top, bottom, shapes, labels, hits, partOf,
    reach: saying.some(({ is }) => is === "line") ? REACH.line : hives.length > 0 ? 0 : REACH.dot,
    lines: finish.grid === false ? [] : ticks.map(yOf),
    ...(window && { window }), ...(finish.opacity !== undefined && { opacity: finish.opacity }),
    newest: () => {
      if (ats.length === 0) return [];
      const last = ats.at(-1)!;
      const box = boxes.at(-1);
      if (box) return [{ name: "", value: placeOf(last, false) }, ...box.said.slice(0, 2)];
      if (answers === "nearest") {
        const all = saying.reduce((all, { points }) => all + points.length, circles.length);
        const seen = window ? hits().length : all;
        return [{ name: "", value: seen < all ? `${numberWords(seen)} of ${countWords(all, "point")}` : countWords(all, "point") }];
      }
      const { rows } = tell(last, known());
      return [{ name: "", value: placeOf(last, false) }, ...rows.map(({ name, words }) => ({ name, value: words }))];
    },
  };
}

/** Where each bar begins and ends, also if they stand on each other. What is below zero goes down. */
function standingOf(bars: MarkOf<"bars">[], stand: NonNullable<Chart["bars"]>): Bar[][] {
  const heights = new Map<string, number>();
  const all = new Map<number, number>();
  for (const { points } of bars) for (const [at, value] of points) all.set(at, (all.get(at) ?? 0) + (value ?? 0));
  return bars.map(({ points }) => points.flatMap(([at, value]) => {
    if (value === null) return [];
    if (stand === "beside") return [{ at, from: 0, to: value }];
    const own = stand === "stacked" ? value : all.get(at) === 0 ? 0 : (value / all.get(at)!) * 100;
    const side = `${at} ${own < 0}`;
    const from = heights.get(side) ?? 0;
    heights.set(side, from + own);
    return [{ at, from, to: from + own }];
  }));
}

type Naming = {
  headOf: (words: string) => string;
  placeOf: (at: number, isFull: boolean) => string;
  nameOf: (series: number) => string;
  colourOf: (series: number) => string;
  xOf: Scale;
  yOf: Scale;
  across: Axis;
  written: Written;
};

/** Every point on its own. */
function singles(layers: Layer[], { headOf, placeOf, nameOf, colourOf, xOf, yOf, across, written }: Naming): Hit[] {
  const hits: Hit[] = [];
  for (const mark of layers) {
    const [name, colour] = [nameOf(mark.series), colourOf(mark.series)];
    const chosen = { is: "dot", colour } as const;
    const said = mark.is === "line" ? mark.said : undefined;
    const names = mark.is === "dots" ? mark.names : undefined;
    (mark.points as Point[]).forEach((point, i) => {
      const [at, value] = point;
      if (value === null) return;
      const tell = (): Told => {
        if (said?.[i]) return { head: name, rows: said[i].flatMap((one) => rowsOf(one, written)) };
        const own = { name, words: written(value) };
        if (!names?.[i]) return { head: headOf(placeOf(at, true)), rows: [own] };
        return { head: names[i], rows: [{ name: across.name ?? "", words: placeOf(at, true) }, own] };
      };
      hits.push({ area: null, at: { x: xOf(at), y: yOf(value) }, chosen, tell, ...(mark.is === "dots" && { row: point }) });
    });
  }
  return hits;
}

const boxWide = (slot: number) => Math.min(WIDEST_BOX, slot * 0.6);

function boxShapes(boxes: Spread[], colour: string, xOf: Scale, yOf: Scale, wide: number): Shape[] {
  const each = (path: (one: Spread, x: number) => string) => boxes.map((one) => path(one, xOf(one.at))).join("");
  const far = boxes.flatMap(({ at, far }) => far.map((value) => ({ x: xOf(at), y: yOf(value) })));
  return [
    {
      is: "whiskers", colour,
      path: each(({ low, from, to, high }, x) =>
        `M${short(x)},${short(yOf(low))}V${short(yOf(from))}M${short(x)},${short(yOf(to))}V${short(yOf(high))}`),
    },
    { is: "boxes", colour, path: each(({ from, to }, x) => block(between(x - wide / 2, wide, yOf(from), yOf(to)))) },
    { is: "middles", colour, path: each(({ middle }, x) => `M${short(x - wide / 2)},${short(yOf(middle))}h${short(wide)}`) },
    ...(far.length > 0 ? [{ is: "far", colour, path: dotsPath(far) } as const] : []),
  ];
}

/** How the values of a chart are written. */
function writtenIn({ finish, up }: Chart, isShare: boolean): Written {
  const format = finish?.format ?? up.format;
  if (format) return numberFormat(format);
  return isShare ? (share) => `${Math.round(share * 100)}%` : numberWords;
}

function rangeWords({ from, to }: { from: number; to: number }, axis: Axis, placeOf: (at: number, isFull: boolean) => string): string {
  if (axis.format) return `${placeOf(from, true)} to ${placeOf(to, true)}`;
  if (axis.is !== "number" || !axis.is_whole) return `${placeWords(from)} to ${placeWords(to)}`;
  return to - from <= 1 ? placeWords(from) : `${placeWords(from)} to ${placeWords(to - 1)}`;
}

/** What one series has at one place. */
function manyWords(all: (number | null)[][], isRange: boolean, written: Written): string {
  const words = (one: number | null) => (one === null ? "empty" : written(one));
  if (all.length <= 3) return all.map((one) => one.map(words).join(isRange ? " to " : "")).join(", ");
  const numbers = all.flat().filter((one) => one !== null);
  if (numbers.length === 0) return "empty";
  return `${numberWords(all.length)} values from ${words(least(numbers))} to ${words(most(numbers))}`;
}

type Rule = MarkOf<"rule">;

const rulePath = ({ is_upright, at }: Rule, xOf: Scale, yOf: Scale, right: number, bottom: number) =>
  is_upright ? `M${short(xOf(at))},${TOP + 6}V${short(bottom)}` : `M0,${short(yOf(at))}H${short(right)}`;

/** The names beside the lines, as far as they do not cover each other. The pointer says the others. */
function ruleLabels(rules: Rule[], across: Axis, xOf: Scale, yOf: Scale, right: number): Label[] {
  const taken: [number, number][] = [];
  return rules.flatMap(({ is_upright, at, name, is_own }): Label[] => {
    if (name === "") return [];
    if (!is_upright) return [{ x: right, y: yOf(at) - 5, words: name, anchor: "end", isClear: true, isOver: true }];
    const words = across.is === "number" && !is_own ? `${name} ${numberWords(at)}` : name;
    const wide = words.length * LETTER;
    const x = xOf(at);
    const sides = [{ from: x + 6, anchor: "start" }, { from: x - 6 - wide, anchor: "end" }] as const;
    const fits = sides.find(({ from }) => from >= 0 && from + wide <= right && taken.every(([a, b]) => from > b + 6 || from + wide < a - 6));
    if (!fits) return [];
    taken.push([fits.from, fits.from + wide]);
    return [{ x: fits.anchor === "start" ? x + 6 : x - 6, y: 20, words, anchor: fits.anchor, isClear: true }];
  });
}

/** A little room on both sides, so that one can tell the bars apart. */
function binBox({ from, to, value }: { from: number; to: number; value: number }, xOf: Scale, yOf: Scale): Box {
  const [left, right] = [xOf(from), xOf(to)];
  const room = right - left > 5 ? 1 : 0.25;
  return between(left + room, right - left - 2 * room, yOf(0), yOf(value));
}
