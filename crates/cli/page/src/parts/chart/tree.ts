// The questions of a model from top to bottom, and what it says in the end.

import { theme } from "../../theme.ts";
import { cssOf, inkOn, strongAs } from "./colours.ts";
import type { Chart, MarkOf, Node } from "./figure.ts";
import { numberFormat } from "./format.ts";
import { cutTo, wideOf } from "./letters.ts";
import { ROUND, block, least, most, spot } from "./paths.ts";
import { NOTHING, REACH, type Box, type Label, type Plot, type Shape } from "./plot.ts";
import { numberWords, rowsOf, shortPercentWords } from "./words.ts";

const TOP = 2;
const HIGH = 42;
/** What a second line of a long name takes. */
const LINE = 15;
/** Between two levels, for the lines and their yes and no. */
const BETWEEN = 38;
/** The widest box of each level, as a part of the whole chart. */
const WIDEST = [0.51, 0.475, 0.3];
/** Between two boxes, and between the edge of one and its words. */
const APART = 7;
const INSIDE = 4;
/** Below the last boxes, to say how many more there are. */
const MORE = 18;
/** A line for nobody, and what one for everybody has more. */
const THIN = 1;
const THICKER = 9;
/** Without amounts. */
const EVEN = 2;
/** How strong the colour of a result is that is as good as a coin, and one that is always right. */
const WEAK = 0.12;
const STRONG = 0.87;

export function treeOf({ series, finish = {} }: Chart, { nodes, of }: MarkOf<"tree">, width: number): Plot | string {
  const [first] = nodes;
  if (!first) return NOTHING;
  const written = finish.format ? numberFormat(finish.format) : numberWords;
  const levels = nodes.map(({ level }) => level);
  const childrenOf = nodes.map((_, i) => nodes.flatMap(({ parent }, child) => (parent === i ? [child] : [])));
  const slot = width / childrenOf.filter(({ length }) => length === 0).length;
  /** What has nothing below it stands beside each other, and a question over the middle of its answers. */
  const middles: number[] = [];
  let used = 0;
  const place = (i: number): number => {
    const own = childrenOf[i]!.map(place);
    middles[i] = own.length > 0 ? (own[0]! + own.at(-1)!) / 2 : (used++ + 0.5) * slot;
    return middles[i]!;
  };
  place(0);
  const nameOf = (node: Node) => (node.is_result ? saysOf(node, series) ?? node.text : node.text);
  // Strong letters are a little wider than those that were measured.
  const roomIn = (wide: number) => (wide - 2 * INSIDE) * 0.92;
  const wideIn = (level: number) => {
    const own = middles.filter((_, i) => levels[i] === level).sort((a, b) => a - b);
    const gaps = own.slice(1).map((x, i) => x - own[i]! - APART);
    const wanted = most(nodes.filter((node) => node.level === level).map((node) => wideOf(nameOf(node)) / 0.92 + 2 * INSIDE + 1));
    return Math.max(1, least([Math.max((WIDEST[level] ?? 1) * width, wanted), width, ...gaps, 2 * own[0]!, 2 * (width - own.at(-1)!)]));
  };
  const depth = most(levels) + 1;
  const names: string[][] = [];
  let y = TOP;
  const rows = Array.from({ length: depth }, (_, level) => {
    const wide = wideIn(level);
    nodes.forEach((node, i) => node.level === level && (names[i] = inTwo(nameOf(node), roomIn(wide))));
    const high = HIGH + LINE * (most(names.filter((_, i) => levels[i] === level).map(({ length }) => length)) - 1);
    const row = { wide, high, y };
    y += high + BETWEEN;
    return row;
  });
  const boxes = levels.map((level, i): Box => {
    const { wide, high, y } = rows[level]!;
    return { x: middles[i]! - wide / 2, y, wide, high };
  });
  const bottom = most(boxes.map(({ y, high }) => y + high)) + TOP;
  const isMore = nodes.some(({ below }) => below > 0);

  const fillOf = ({ is_result, series: own, score }: Node) => {
    if (!is_result || own === null) return "amountNone" as const;
    const sure = score === null ? 1 : Math.max(0, score * 2 - 1);
    return strongAs(series[own]!.colour, WEAK + sure * (STRONG - WEAK));
  };
  /** As much as there is room for, and all of it is beside the pointer. */
  const lineOf = (node: Node, room: number): string => {
    const { is_result, amount, score } = node;
    const many = amount === null ? null : written(amount);
    const sure = score === null ? null : shortPercentWords(score * 100);
    const answer = saysOf(node, series);
    const says = answer === null ? "" : ` ${answer}`;
    const all = is_result
      ? [many && sure && `${sure} of ${many}`, sure ?? (many && `${many} ${of}`), sure ?? many]
      : [many && sure && `${many} ${of}, ${sure}${says}`, many && sure && `${many} ${of}, ${sure}`, many && sure && `${many}, ${sure}`, many && `${many} ${of}`, many ?? sure];
    return all.filter((words) => words !== null).find((words) => wideOf(words) <= room) ?? "";
  };

  const lines = nodes.flatMap(({ parent, amount }, i): Shape[] => {
    if (parent === null) return [];
    const [from, to] = [boxes[parent]!, boxes[i]!];
    const [x1, x2, y1, y2] = [middles[parent]!, middles[i]!, from.y + from.high, to.y];
    const half = (y1 + y2) / 2;
    const thick = amount === null || !first.amount ? EVEN : THIN + Math.min(1, amount / first.amount) * THICKER;
    return [{ is: "line", colour: "var(--colours-wire)", thick, path: `M${spot(x1, y1)}C${spot(x1, half)} ${spot(x2, half)} ${spot(x2, y2)}` }];
  });
  const labels = nodes.flatMap((node, i): Label[] => {
    const { x, y, wide, high } = boxes[i]!;
    const middle = x + wide / 2;
    const fill = fillOf(node);
    const ink = inkOn(fill === "amountNone" ? theme.colours.amountNone : fill);
    const second = lineOf(node, wide - 2 * INSIDE);
    const lines = [...names[i]!.map((words) => ({ words })), ...(second === "" ? [] : [{ words: second, isCalm: true }])].filter(({ words }) => words !== "");
    const up = node.parent === null ? null : middles[node.parent]!;
    return [
      ...lines.map((line, i): Label => ({ x: middle, y: y + high / 2 + 4.8 + (i - (lines.length - 1) / 2) * 16.5, anchor: "middle", ink, ...line })),
      ...(node.way === "" || up === null ? [] : [{ x: (up + middle) / 2 + (middle < up ? -13 : 10), y: y - 21, words: node.way, anchor: middle < up ? "end" : "start" } as const]),
      ...(node.below > 0 ? [{ x: middle, y: y + high + 14, words: cutTo(`${numberWords(node.below)} more`, wide), anchor: "middle" } as const] : []),
    ];
  });
  return {
    width, height: bottom + (isMore ? MORE : 0), right: width, top: TOP, bottom, lines: [], reach: REACH.dot, newest: () => [], labels,
    shapes: [...lines, ...nodes.map((node, i): Shape => {
      const fill = fillOf(node);
      return { is: "bars", colour: fill === "amountNone" ? "var(--colours-amountNone)" : cssOf(fill), path: block(boxes[i]!, ROUND.track) };
    })],
    hits: () => nodes.map((node, i) => {
      const box = boxes[i]!;
      return {
        area: box, at: { x: middles[i]!, y: box.y + box.high / 2 }, chosen: { is: "box", box },
        tell: () => ({ head: nameOf(node), rows: node.said.flatMap((said) => rowsOf(said, written)) }),
      };
    }),
  };
}

/** What the model says there. Rare answers have one colour together, and each its own name. */
export const saysOf = ({ series: own, says }: Node, series: Chart["series"]): string | null => (own === null ? null : says ?? series[own]!.name);

/** In a second line, if there is no room for all of it in one. */
function inTwo(words: string, room: number): string[] {
  if (wideOf(words) <= room) return [words];
  const all = words.split(" ");
  const many = all.findIndex((_, i) => wideOf(all.slice(0, i + 1).join(" ")) > room);
  // Not even the first word has room.
  if (many <= 0) return [cutTo(words, room)];
  return [all.slice(0, many).join(" "), cutTo(all.slice(many).join(" "), room)];
}
