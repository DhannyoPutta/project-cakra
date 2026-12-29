// A chart between two scales: one from left to right, and one with numbers that goes up.

import { arrowHit, arrowKey, arrowShapes, sizeOf, TALLER } from "./arrows.ts";
import { acrossOf, belowOf, placed, upOf, WIDEST_BAR, wordsAt } from "./axes.ts";
import { boxShapes, frameOf } from "./boxes.ts";
import { circleHit, circleNames, circlesOf, circleShapes } from "./bubbles.ts";
import { numberAt, type Part } from "./closer.ts";
import { cssOf, inkOn } from "./colours.ts";
import type { Axis, Chart, Mark, MarkOf, Point, Sign } from "./figure.ts";
import { numberFormat, percentFormat, type Written } from "./format.ts";
import { heightOf, hexagonHit, hexagonShapes, middleOf as roundOf, ofAll, widthOf } from "./hexagons.ts";
import { cutTo, wideOf, widestOf } from "./letters.ts";
import { areaPath, between, block, dotsPath, least, linePath, most, short, stairs, stepsPath, type Scale } from "./paths.ts";
import { NOTHING, REACH, type Box, type Hit, type Label, type Plot, type Shape, type Spot, type Told } from "./plot.ts";
import { isHollow, signPath } from "./signs.ts";
import { countWords, numberWords, placeWords, rowsOf, valueWords } from "./words.ts";

/** For the numbers on the right, and the words below. */
const RIGHT = 38;
const BELOW = 22;
const TOP = 10;
/** The same with the name of a line above everything. */
const TOP_NAMED = 24;
/** From one row of names above to the next. */
const LOWER = 16;
/** With its value on it. */
const WIDEST_SAYING = 34;
/** Between the words below and the name of that axis. */
const LINE = 18;
/** Of an axis, in letters, to have room beside the chart. */
const LONGEST_NAME = 12;
/** A line with dashes that is one of the data, and not only a help. */
const OWN_DASHES = 1.8;
/** The edge between two areas that stand on each other, in the colour behind them. */
const SEAM = { is: "line", colour: "var(--colours-card)", thick: 1.2 } as const;
/** Outside of every chart. */
const FAR = 1e6;
/** Of more points, single ones cannot be told apart, and a canvas is quicker. */
const MOST_DOTS = 1000;

const DAY = 86_400_000;

/** One beside others above the same word. */
const CROWDED = 3.6;

const NOTHING_BETWEEN = "There is nothing between these two ends.";

type Layer = MarkOf<"line" | "bars" | "dots" | "area">;
type Standing = MarkOf<"line" | "bars">;
/** One bar of a series, and the ends of it as numbers. */
type Bar = { at: number; from: number; to: number };

export function scaledOf(chart: Chart, width: number, usual: number): Plot | string {
  const { across, up, series, marks } = chart;
  const finish = chart.finish ?? {};
  const height = usual + (finish.height === undefined && marks.some(({ is }) => is === "arrows") ? TALLER : 0);
  const ends = across.is === "words" ? { from: null, to: null } : across;
  const isIn = (at: number) => at >= (ends.from ?? -Infinity) && at <= (ends.to ?? Infinity);
  const layers = marks.filter((mark): mark is Layer => "points" in mark);
  const bins = marks.flatMap((mark) => (mark.is === "bins" ? mark.bins : []));
  const boxMarks = marks.filter((mark) => mark.is === "boxes");
  const boxes = boxMarks.flatMap(({ boxes }) => boxes);
  const rules = marks.filter((mark) => mark.is === "rule");
  const zones = marks.filter((mark) => mark.is === "zone");
  const notes = marks.filter((mark) => mark.is === "note");
  const corners = marks.filter((mark) => mark.is === "corner");
  const bars = layers.filter((mark) => mark.is === "bars");
  // These have a size, and all of it has to be inside.
  const circles = circlesOf(marks.filter((mark) => mark.is === "bubbles"));
  const hives = marks.filter((mark) => mark.is === "hexagons");
  const arrowMarks = marks.filter((mark) => mark.is === "arrows");
  const arrows = arrowMarks.flatMap(({ arrows }) => arrows);
  const sized = [...circles, ...arrows, ...hives.flatMap(({ hexagons }) => hexagons)];
  const filled = layers.filter((mark) => mark.is === "line").filter(({ is_filled }) => is_filled);
  const stand = bars.length + filled.length > 0 ? (chart.bars ?? "beside") : "beside";
  /** What stands on each other, and what begins at nothing. */
  const standers: Standing[] = bars.length > 0 || stand === "beside" ? bars : filled;
  const standing = standingOf(standers, stand);
  const isStanding = (mark: Layer) => standers.includes(mark as Standing);
  const values = [
    ...layers.flatMap((mark) => (isStanding(mark) ? [] : (mark.points as (number | null)[][]).flatMap(([at, ...all]) => (isIn(at!) ? all : [])))).filter((one) => one !== null),
    ...standing.flat().flatMap(({ from, to }) => [from, to]),
    ...bins.map(({ value }) => value),
    ...sized.filter(({ at }) => isIn(at)).map(({ value }) => value),
    ...boxes.flatMap(({ low, high, far }) => [low, high, ...far]),
  ];
  // Somebody can have chosen a part without anything in it.
  if (values.length === 0) return (ends.from ?? ends.to ?? null) === null ? NOTHING : NOTHING_BETWEEN;
  // A bar says how much by how long it is, so it begins at nothing.
  if (bins.length > 0 || bars.length > 0 || filled.length > 0) values.push(0);
  const [lowest, highest] = [least(values), most(values)];
  // So near to nothing that one expects to see it.
  if (boxes.length > 0 && lowest > 0 && lowest < highest / 3) values.push(0);
  values.push(...rules.flatMap(({ is_upright, at }) => (is_upright ? [] : [at])));
  values.push(...zones.flatMap(({ is_upright, from, to }) => (is_upright ? [] : [from, to].filter((at) => at !== null))));
  values.push(...notes.map(({ up }) => up));
  const isShare = stand === "shares";
  const { ticks, words: plain, from: lowEnd, to: highEnd } = upOf(up, values, isShare, bins.length > 0 || bars.length > 0, isShare || chart.percent !== undefined);
  const words = chart.percent && !up.format ? plain.map((word) => `${word}%`) : plain;
  // A short name stands between the numbers, and a long one above them.
  const isShort = up.name !== null && up.name.length <= LONGEST_NAME;
  const beside = isShort && up.is_named ? [...words, up.name!] : words;
  const right = width - Math.max(RIGHT, widestOf(beside) + 8);
  const hasNameAbove = up.name !== null && !isShort;
  const hasRulesAbove = rules.some(({ is_upright, name }) => is_upright && name !== "");
  /** The names of the lines stand below that of the axis, or they would cover each other. */
  const lower = hasNameAbove && hasRulesAbove ? LOWER : 0;
  const top = (hasNameAbove || hasRulesAbove || notes.length > 0 ? TOP_NAMED : TOP) + lower;
  const bottom = height - BELOW - (across.is_named ? LINE : 0);
  const place = (from: number, to: number) => placed(up.is === "number" && up.is_log, lowEnd, highEnd, from, to);
  const plainly = place(bottom, top);
  const isCut = [across, up].some((axis) => axis.is !== "words" && (axis.from ?? axis.to ?? null) !== null);
  const size = sizeOf(arrows.filter(({ at }) => isIn(at)), right, bottom - top);
  /** So much room has an arrow at the edge, whichever way it goes. */
  const half = arrows.length > 0 ? size.high / 2 : 0;
  const spans = isCut ? [] : [
    ...arrows.map(({ value }) => [plainly(value) + half, plainly(value) - half]),
    ...circles.map(({ value, r }) => [plainly(value) + r, plainly(value) - r]),
    ...hives.flatMap(({ hexagons, high }) => hexagons.map((one) => heightOf(one, high).map(plainly))),
  ] as [number, number][];
  const yOf = place(least([bottom, ...spans.map(([low]) => 2 * bottom - low)]), most([top, ...spans.map(([, high]) => 2 * top - high)]));
  /** What has an area ends where the chart ends. */
  const yIn = (value: number) => Math.max(top, Math.min(bottom, yOf(value)));
  const written = writtenIn(chart, isShare);
  /** What else belongs to a place, such as a score. It is never a percentage of the axis. */
  const asNumber = writtenIn({ ...chart, percent: undefined }, false);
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
  const wide = [...bars.map(({ points }) => points.map(([at]) => at)), ...boxMarks.map(({ boxes }) => boxes.map(({ at }) => at))];
  const { xOf, slot, from, to } = acrossOf(across, [...ats, ...edges], right, wide, Math.max(1, columns), bins, Math.max(3, half + 1, ...circles.map(({ r }) => r + 1)));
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

  /** Only a median lies on its points. */
  const isMiddle = boxMarks.some(({ style }) => style === "middle");
  // Behind everything the wide ones, and on top what is thin.
  const order: Mark["is"][] = ["zone", "hexagons", "area", "bins", "bars", ...(isMiddle ? ["dots", "boxes"] as const : ["boxes", "dots"] as const), "line", "corner", "rule"];
  const drawn = order.flatMap((is) => marks.filter((mark) => mark.is === is)).flatMap((mark): Shape[] => {
    if (mark.is === "rule") {
      return [{ is: mark.is_event ? "event" : "rule", path: rulePath(mark, middleOf, yOf, right, TOP + 6 + lower, bottom), ...(mark.colour && { colour: cssOf(mark.colour) }) }];
    }
    if (mark.is === "zone") return [{ is: "zone", colour: cssOf(mark.colour), path: block(zoneBox(mark), 0) }];
    if (mark.is === "corner") return [{ is: "rule", path: `M0,${short(yIn(mark.up))}H${short(xOf(mark.at))}V${short(bottom)}` }];
    if (mark.is === "hexagons") return hexagonShapes(mark, finish.amounts, xOf, yOf);
    if (!("series" in mark)) return [];
    const colour = colourOf(mark.series);
    switch (mark.is) {
      case "bins": return [{ is: "bars", colour, path: mark.bins.map((bin) => block(binBox(bin, xOf, yIn))).join("") }];
      case "area": return [{ is: "area", colour, path: areaPath(mark.is_steps ? stairs(mark.points) : mark.points, xOf, yOf) }];
      case "line": {
        const { sign, is_dashed } = series[mark.series]!;
        const is = mark.is_dashed || is_dashed ? "dashes" : "line";
        // One that only helps to read the others stays thin.
        const thick = mark.is_guide ? undefined : finish.thick ?? (is_dashed ? OWN_DASHES : undefined);
        const own = standers.indexOf(mark);
        if (own >= 0) {
          const tops = new Map(standing[own]!.map((bar) => [bar.at, bar]));
          const top = (at: number) => tops.get(at)?.to ?? null;
          return [
            { is: "bars", colour, path: areaPath(mark.points.map(([at]) => [at, tops.get(at)?.from ?? null, top(at)]), xOf, yIn) },
            { ...SEAM, path: linePath(mark.points.map(([at]) => [at, top(at)]), xOf, yOf) },
          ];
        }
        const line = { is, colour, path: mark.is_steps ? stepsPath(mark.points, xOf, yOf, mark.is_falling ? 100 : 0) : linePath(mark.points, xOf, yOf), ...(thick !== undefined && { thick }) } as const;
        const area = mark.is_filled ? [{ is: "area", colour, path: areaPath(mark.points.map(([at, value]) => [at, value === null ? null : 0, value]), xOf, yIn) } as const] : [];
        return [...area, line, ...(sign === undefined || mark.is_guide ? [] : [signs(sign, mark.points, colour)])];
      }
      // A word can have a colour of its own.
      case "dots": return [...Map.groupBy(mark.points, ([at]) => colourOf(mark.series, Math.round(at)))].map(([colour, points]): Shape => (isCloud
        ? { is: "cloud", colour, spots: spotsOf(points).filter(({ x, y }) => x >= 0 && x <= right && y >= top - 1 && y <= bottom + 1) }
        : isMiddle && !series[mark.series]!.sign ? { is: "far", colour, thick: CROWDED, path: dotsPath(spotsOf(points.filter(([at]) => isIn(at)))) }
        // In a row they lie on each other, and the edge of each would hide the one before.
        : mark.said && !series[mark.series]!.sign ? { is: "far", colour, path: dotsPath(spotsOf(points.filter(([at]) => isIn(at)))) }
        : signs(series[mark.series]!.sign ?? "dot", points, colour)));
      case "boxes": return [...Map.groupBy(mark.boxes.filter(({ at }) => isIn(at)), ({ at }) => colourOf(mark.series, at))]
        .flatMap(([colour, own]) => boxShapes(own, mark.style, colour, xOf, yOf, slot));
      case "bars": {
        const own = bars.indexOf(mark);
        return inColours(mark.series, standing[own]!, (bar) => block(barBox(bar, own))).map((one) => ({ is: "bars", ...one }));
      }
      // Those without two scales are drawn elsewhere.
      default: return [];
    }
  });

  const round = { xOf, yOf, paintOf };
  const paint = arrowMarks[0] ? paintOf(arrowMarks[0].series) : "blue";
  const flying = { xOf, yOf, paint };
  const shapes = [...circleShapes(circles, round), ...drawn, ...arrowShapes(arrows.filter(({ at }) => isIn(at)), size, flying)];

  // With ends that somebody chose, some of it can be outside.
  const window = isCut ? { x: 0, y: top - 1, wide: right, high: bottom - top + 2 } : undefined;
  const answers = chart.answers ?? (sized.length > 0 || (layers.length > 0 && layers.every(({ is }) => is === "dots")) ? "nearest" : "place");
  const placeAt = wordsAt(across, ats, chart.percent === "both");
  const placeOf = (at: number, isFull: boolean) => (chart.percent === "both" && !across.format ? `${placeAt(at, isFull)}%` : placeAt(at, isFull));
  const headOf = (words: string) => (across.is === "number" && across.name ? `${across.name} ${words}` : words);
  // What only helps to read the others has nothing to say itself.
  const saying = layers.filter((mark) => !((mark.is === "line" || mark.is === "area") && mark.is_guide));
  /** What each series has at each place, with the number of the point. */
  const known = () => saying.map(({ points }) =>
    Map.groupBy((points as [number, ...(number | null)[]][]).map((point, i) => ({ point, i })), ({ point: [at] }) => at));
  const nearestTo = (x: number) => ats.reduce((best, at) => (Math.abs(xOf(at) - x) < Math.abs(xOf(best) - x) ? at : best), ats[0]!);
  const happened = Map.groupBy(rules.filter(({ is_event, name }) => is_event && name !== ""), ({ at }) => nearestTo(xOf(at)));
  const tell = (at: number, all: ReturnType<typeof known>): Told => {
    const together = standers.reduce((sum, { points }) => sum + (points.find(([place]) => place === at)?.[1] ?? 0), 0);
    const rows = saying.flatMap((mark, i): Told["rows"] => {
      const own = all[i]!.get(at);
      if (!own) return [];
      const { name } = series[mark.series]!;
      const colour = colourOf(mark.series, at);
      const value = own[0]!.point[1] ?? null;
      if (mark.is === "line" && mark.said) {
        const said = own.flatMap(({ i }) => mark.said![i]!);
        if (series.length === 1) return said.flatMap((one) => rowsOf(one, asNumber));
        return [{ name, colour, words: said.map(({ value }) => valueWords(value, asNumber)).join(", ") }];
      }
      if (isShare && isStanding(mark) && value !== null) {
        return [{ name, colour, words: valueWords({ count: value, all: together, of: "all", is_amount: true }, amount) }];
      }
      const words = manyWords(own.map(({ point: [, ...all] }) => all), mark.is === "area", written);
      const count = "rows" in mark ? mark.rows?.[own[0]!.i] : undefined;
      if (count === undefined) return [{ name, colour, words }];
      if (saying.length > 1) return [{ name, colour, words: `${words} (${countWords(count, "row")})` }];
      return [{ name, colour, words }, { name: "Rows", words: numberWords(count) }];
    });
    const isThere = standers.some(({ points }) => (points.find(([place]) => place === at)?.[1] ?? null) !== null);
    if (stand === "stacked" && standers.length > 1 && isThere) rows.push({ name: "All", words: written(together) });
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
    if (answers === "nearest") {
      const all = [
        ...singles(saying, { headOf, placeOf, xOf, yOf, across, nameOf: (index) => series[index]!.name, colourOf, written, asNumber }),
        ...sizes(),
      ].sort((a, b) => a.at.x - b.at.x);
      const [first, last] = [xOf(from) - 0.5, xOf(to) + 0.5];
      return window ? all.filter(({ at: { x, y } }) => x >= first && x <= last && y >= top - 1 && y <= bottom + 1) : all;
    }
    if (boxes.length > 0) {
      return boxMarks.flatMap(({ boxes, style }) => boxes.map((one) => ({ one, style }))).filter(({ one: { at } }) => isIn(at)).sort((a, b) => a.one.at - b.one.at).map(({ one, style }): Hit => {
        const box = frameOf(one, style, xOf, yIn, slot);
        return {
          area: strip(ats.indexOf(one.at)),
          at: { x: box.x + box.wide / 2, y: box.y },
          chosen: { is: "box", box },
          tell: () => ({ head: headOf(placeOf(one.at, true)), rows: one.said.flatMap((said) => rowsOf(said, asNumber)) }),
        };
      });
    }
    if (bars.length > 0 && stand !== "beside" && saying.every(({ is }) => is === "bars")) {
      return ats.flatMap((at, i): Hit[] => {
        const own = bars.flatMap(({ points, series }, j) => {
          const [value, bar] = [points.find(([place]) => place === at)?.[1] ?? null, standing[j]!.find((one) => one.at === at)];
          return value === null || !bar ? [] : [{ value, index: series, box: barBox(bar, j) }];
        });
        if (own.length === 0) return [];
        const total = own.reduce((sum, { value }) => sum + value, 0);
        // What goes down has no share of the rest.
        const hasShares = own.every(({ value }) => value >= 0);
        const [highest, lowest] = [least(own.map(({ box }) => box.y)), most(own.map(({ box }) => box.y + box.high))];
        return own.map(({ value, box, index }): Hit => {
          // Beside a bar and above all of them, the nearest one counts.
          const from = box.y === highest ? -FAR : box.y;
          const to = box.y + box.high === lowest ? FAR : box.y + box.high;
          return {
            area: { ...strip(i), y: from, high: to - from },
            at: { x: box.x + box.wide / 2, y: box.y },
            chosen: { is: "box", box },
            tell: () => {
              const said = hasShares ? { count: value, all: total, of: placeOf(at, false), is_amount: true } : value;
              return { head: `${series[index]!.name}, ${placeOf(at, true)}`, rows: rowsOf({ name: chart.what ?? "Value", value: said }, amount) };
            },
          };
        });
      });
    }
    const all = known();
    return ats.map((at, i): Hit => {
      const x = xOf(at);
      const spots = saying.flatMap((mark, j) => {
        const { is, series: index } = mark;
        const tops = () => standing[standers.indexOf(mark as Standing)]!.filter((bar) => bar.at === at).map(({ to }) => to);
        const own = is === "bars" ? [] : isStanding(mark) ? tops() : (all[j]!.get(at) ?? []).flatMap(({ point: [, ...values] }) => values);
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
    ...arrows.map((one) => arrowHit(one, size, flying, () => ({ head: headOf(placeOf(one.at, true)), rows: one.said.flatMap((said) => rowsOf(said, asNumber)) }))),
    ...hives.flatMap((mark) => mark.hexagons.map((one) => hexagonHit(one, mark, xOf, yOf, () => ({
      // Its middle can stand at any hour, and means the nearest day.
      head: headOf(placeOf(across.is === "time" && across.is_day ? Math.round(one.at / DAY) * DAY : roundOf(one.at, mark.wide), true)),
      rows: [{ name: mark.name, words: written(roundOf(one.value, mark.high)) }, ...rowsOf(ofAll(one.rows, mark.all))],
    })))),
  ];

  /** The value of each bar, on it if there is room, or else above it. */
  const valueLabels = (): Label[] => {
    const one = (box: Box, value: number, paint: string, isBelow: boolean): Label[] => {
      const words = written(value);
      if (wideOf(words) > Math.max(box.wide, slot / Math.max(1, columns)) - 2) return [];
      const x = box.x + box.wide / 2;
      const isOn = box.high >= 18 && wideOf(words) <= box.wide + 2;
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
    ...(up.name ? [{ x: width, y: isShort ? Math.min(yOf(ticks.at(-1)!) + 26, (yOf(ticks.at(-1)!) + yOf(ticks.at(-2) ?? lowEnd)) / 2 + 4.5) : 12, words: up.name, anchor: "end" } as Label] : []),
    ...belowOf(across, ats, { from, to, slot, right, y: bottom + BELOW - 4 }, middleOf, placeOf),
    ...(across.is_named && across.name ? [{ x: right / 2, y: height - 4, words: across.name, anchor: "middle" } as Label] : []),
    ...zones.flatMap((zone): Label[] => {
      const { x, y, wide } = zoneBox(zone);
      if (zone.name === "") return [];
      // A narrow one at the right edge has its name on the left.
      const [isRight, end] = [x + 6 + wideOf(zone.name) <= right, Math.min(right, x + wide) - 6];
      return [isRight ? { x: x + 6, y: y + 14, words: zone.name, anchor: "start" } : { x: end, y: y + 14, words: cutTo(zone.name, end), anchor: "end" }];
    }),
    ...(finish.values ? valueLabels() : []),
    ...circleNames(circles, round, { x: 0, y: 0, wide: right, high: bottom }),
    ...ruleLabels(rules.filter(({ is_upright, at }) => (is_upright ? isIn(at) : at >= lowEnd && at <= highEnd)), across, middleOf, yOf, right, 20 + lower),
    ...corners.filter(({ at, name }) => name !== "" && isIn(at)).map(({ at, name }): Label => {
      const words = `${name} ${across.format ? placeOf(at, false) : (finish.format ? numberFormat(finish.format) : numberWords)(at)}`;
      const isRight = xOf(at) + 6 + wideOf(words) <= right;
      return { x: xOf(at) + (isRight ? 6 : -6), y: bottom - 8, words, anchor: isRight ? "start" : "end", isClear: true, isOver: true };
    }),
    ...notes.filter(({ at }) => isIn(at)).map(({ at, up, text }): Label => {
      const half = wideOf(text) / 2;
      return { x: Math.max(half, Math.min(right - half, middleOf(at))), y: yIn(up) - 7, words: text, anchor: "middle", isClear: true, isOver: true };
    }),
  ];
  return {
    width, height, right, top, bottom, shapes, labels, hits, partOf,
    reach: saying.some(({ is }) => is === "line") ? REACH.line : hives.length > 0 ? 0 : REACH.dot,
    lines: finish.grid === false ? [] : ticks.map(yOf),
    key: arrowKey(size, paint, written),
    ...(window && { window }), ...(finish.opacity !== undefined && { opacity: finish.opacity }),
    newest: () => {
      if (ats.length === 0) return [];
      const last = ats.at(-1)!;
      const box = boxes.find(({ at }) => at === (isMiddle ? Math.round(last) : last));
      if (box) return [{ name: "", value: placeOf(last, false) }, ...(boxMarks.some(({ style }) => style === "candle") ? box.said : box.said.slice(0, 2))];
      if (answers === "nearest") {
        const all = saying.reduce((all, { points }) => all + points.length, circles.length + arrows.length);
        const seen = window ? hits().length : all;
        return [{ name: "", value: seen < all ? `${numberWords(seen)} of ${countWords(all, "point")}` : countWords(all, "point") }];
      }
      const { rows } = tell(last, known());
      return [{ name: "", value: placeOf(last, false) }, ...rows.map(({ name, words }) => ({ name, value: words }))];
    },
  };
}

/** Where each bar begins and ends, also if they stand on each other. What is below zero goes down. */
function standingOf(bars: Standing[], stand: NonNullable<Chart["bars"]>): Bar[][] {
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
  colourOf: (series: number, at?: number) => string;
  xOf: Scale;
  yOf: Scale;
  across: Axis;
  written: Written;
  asNumber: Written;
};

/** Every point on its own. */
function singles(layers: Layer[], naming: Naming): Hit[] {
  const { xOf, yOf } = naming;
  const hits: Hit[] = [];
  for (const mark of layers) {
    (mark.points as Point[]).forEach(([at, value], i) => {
      if (value !== null) hits.push(new Single(mark, i, { x: xOf(at), y: yOf(value) }, naming));
    });
  }
  return hits;
}

/** One point. Many thousand of them can wake at once, so each finds out its colour and its words
 * only when it is chosen. */
class Single implements Hit {
  readonly area = null;
  readonly at: Spot;
  readonly #mark: Layer;
  readonly #i: number;
  readonly #naming: Naming;

  constructor(mark: Layer, i: number, at: Spot, naming: Naming) {
    this.at = at;
    this.#mark = mark;
    this.#i = i;
    this.#naming = naming;
  }

  get #point() {
    return this.#mark.points[this.#i] as [number, number];
  }

  get chosen() {
    return { is: "dot", colour: this.#naming.colourOf(this.#mark.series, Math.round(this.#point[0])) } as const;
  }

  get row(): Point | undefined {
    return this.#mark.is === "dots" ? (this.#mark.homes?.[this.#i] ?? this.#point) : undefined;
  }

  /** Can be called without its point, like those of all others. */
  get tell() {
    return () => this.#told();
  }

  #told(): Told {
    const [mark, i, [at, value]] = [this.#mark, this.#i, this.#point];
    const { headOf, placeOf, nameOf, across, written, asNumber } = this.#naming;
    const name = nameOf(mark.series);
    if ((mark.is === "line" || mark.is === "dots") && mark.said?.[i]) return { head: name, rows: mark.said[i].flatMap((one) => rowsOf(one, asNumber)) };
    const own = { name, words: written(value) };
    const named = mark.is === "dots" ? mark.names?.[i] : undefined;
    if (!named) return { head: headOf(placeOf(at, true)), rows: [own] };
    return { head: named, rows: [{ name: across.name ?? "", words: placeOf(at, true) }, own] };
  }
}

/** How the values of a chart are written. */
function writtenIn({ finish, up, percent }: Chart, isShare: boolean): Written {
  const format = finish?.format ?? up.format;
  if (format) return (percent ? percentFormat : numberFormat)(format);
  return isShare ? (share) => `${Math.round(share * 100)}%` : numberWords;
}

export function rangeWords({ from, to }: { from: number; to: number }, axis: Axis, placeOf: (at: number, isFull: boolean) => string): string {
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

const rulePath = ({ is_upright, at }: Rule, xOf: Scale, yOf: Scale, right: number, top: number, bottom: number) =>
  is_upright ? `M${short(xOf(at))},${top}V${short(bottom)}` : `M0,${short(yOf(at))}H${short(right)}`;

/** The names beside the lines, as far as they do not cover each other. The pointer says the others. */
function ruleLabels(rules: Rule[], across: Axis, xOf: Scale, yOf: Scale, right: number, y: number): Label[] {
  const taken: [number, number][] = [];
  return rules.flatMap(({ is_upright, at, name, is_own }): Label[] => {
    if (name === "") return [];
    if (!is_upright) return [{ x: right, y: yOf(at) - 5, words: name, anchor: "end", isClear: true, isOver: true }];
    const words = across.is === "number" && !is_own ? `${name} ${numberWords(at)}` : name;
    const wide = wideOf(words);
    const x = xOf(at);
    const sides = [{ from: x + 6, anchor: "start" }, { from: x - 6 - wide, anchor: "end" }] as const;
    const isFree = (from: number, wide: number) => taken.every(([a, b]) => from > b + 6 || from + wide < a - 6);
    const fits = sides.find(({ from }) => from >= 0 && from + wide <= right && isFree(from, wide));
    if (!fits) {
      // Somebody wrote it, so a part of it is better than nothing.
      const [isRight, room] = [right - x > x, Math.max(right - x, x) - 6];
      const own = cutTo(words, room);
      const from = isRight ? x + 6 : x - 6 - wideOf(own);
      if (!is_own || wideOf(own) > room || !isFree(from, wideOf(own))) return [];
      taken.push([from, from + wideOf(own)]);
      return [{ x: isRight ? x + 6 : x - 6, y, words: own, anchor: isRight ? "start" : "end", isClear: true }];
    }
    taken.push([fits.from, fits.from + wide]);
    return [{ x: fits.anchor === "start" ? x + 6 : x - 6, y, words, anchor: fits.anchor, isClear: true }];
  });
}

/** A little room on both sides, so that one can tell the bars apart. */
function binBox({ from, to, value }: { from: number; to: number; value: number }, xOf: Scale, yOf: Scale): Box {
  const [left, right] = [xOf(from), xOf(to)];
  const room = right - left > 5 ? 1 : 0.25;
  return between(left + room, right - left - 2 * room, yOf(0), yOf(value));
}
