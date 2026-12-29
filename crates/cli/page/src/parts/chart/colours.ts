// The colours of a chart: those of the theme by their names, any that a person chose, and those
// that change with an amount.

import { theme } from "../../theme.ts";
import type { Amounts, Hue, Paint, Ramp } from "./figure.ts";

/** The names of the theme for each colour that somebody can name. */
const NAMED = {
  blue: "seriesBlue", orange: "seriesOrange", teal: "seriesTeal", purple: "seriesPurple", grey: "seriesGrey",
  // Not for people to choose.
  calm: "seriesCalm",
  green: "light", yellow: "note", red: "extreme",
} as const;

const isNamed = (paint: Paint): paint is keyof typeof NAMED => Object.hasOwn(NAMED, paint);

/** For a style. */
export const cssOf = (paint: Paint) => (isNamed(paint) ? `var(--colours-${NAMED[paint]})` : paint);
export const hueOf = Object.fromEntries((["blue", "orange", "teal", "purple", "grey"] as const).map((hue) => [hue, cssOf(hue)])) as Record<Hue, string>;

const hexOf = (paint: Paint) => (isNamed(paint) ? theme.colours[NAMED[paint]] : paint);

type Colour = [number, number, number];
/** Where on the way it is, from 0 to 1, and its colour. */
type Stop = [at: number, colour: Colour];

const { amountLow, amountMain, amountHigh, amountWrongLow, amountWrong, amountNone, card, onLight, onDark } = theme.colours;

const MIDDLE = Number.parseFloat(theme.shapes.amountMain) / 100;

const read = (hex: string) => [1, 3, 5].map((at) => Number.parseInt(hex.slice(at, at + 2), 16)) as Colour;
const mix = (one: Colour, other: Colour, share: number) => one.map((part, i) => Math.round(part + (other[i]! - part) * share)) as Colour;
const write = (colour: Colour) => `#${colour.map((part) => part.toString(16).padStart(2, "0")).join("")}`;

const MAIN: Stop[] = [[0, read(amountLow)], [MIDDLE, read(amountMain)], [1, read(amountHigh)]];
const WRONG: Stop[] = [[0, read(amountWrongLow)], [1, read(amountWrong)]];
/** From close to the card, over the colour, to a light one of the same kind. */
const rampOf = (paint: Paint): Stop[] => {
  const own = read(hexOf(paint));
  return [[0, mix(read(card), own, 0.12)], [MIDDLE, own], [1, mix(own, read(onDark), 0.55)]];
};

/** A colour on the way from one to the other. */
export const paintBetween = (one: Paint, other: Paint, share: number) => write(mix(read(hexOf(one)), read(hexOf(other)), share));

/** From the card itself to the full colour. */
export const strongAs = (paint: Paint, share: number) => paintBetween(card, paint, share);
/** Behind words of a card, so calm that one still reads them. */
export const softOf = (paint: Paint) => paintBetween(card, paint, 0.27);

const inkFor = (colour: Colour) => (contrast(colour, read(onLight)) > contrast(colour, read(onDark)) ? onLight : onDark);
/** Words that are easy to read on this colour. */
export const inkOn = (paint: Paint) => inkFor(read(hexOf(paint)));

function along(stops: Stop[], share: number): { fill: string; ink: string } {
  const at = Math.max(0, Math.min(1, share));
  const next = Math.max(1, stops.findIndex(([place]) => place >= at));
  const [[from, one], [to, other]] = [stops[next - 1]!, stops[next]!];
  const colour = mix(one, other, (at - from) / (to - from));
  return { fill: write(colour), ink: inkFor(colour) };
}

/** From dark to light, `share` from 0 to 1. `own` is a colour that somebody chose for it. */
export const amountOf = (tone: "main" | "wrong", share: number, own?: Paint) =>
  along(own !== undefined ? rampOf(own) : tone === "wrong" ? WRONG : MAIN, share);

/** The colour of an amount between these two. With a `middle`, what is equally far from it on both
 * sides is equally strong. */
export function amountIn({ from, to }: { from: number; to: number }, { colour, below, middle }: Amounts, value: number) {
  if (middle === undefined) return amountOf("main", to > from ? (value - from) / (to - from) : 1, colour);
  const far = Math.max(Math.abs(to - middle), Math.abs(from - middle)) || 1;
  const share = Math.abs(value - middle) / far;
  return value < middle ? along(rampOf(below ?? "orange"), share) : along(rampOf(colour ?? "blue"), share);
}

/** The colour of an amount on this ramp, also if somebody chose others. Without own ones, both sides
 * of a middle go from grey to the colours for less and for more than nothing. */
export function amountOn(ramp: Ramp, own: Amounts | undefined, value: number) {
  const { middle } = ramp;
  if (middle === undefined || own !== undefined) return amountIn(ramp, { ...(middle !== undefined && { middle }), ...own }, value);
  const far = Math.max(ramp.to - middle, middle - ramp.from) || 1;
  return along([[0, read(amountNone)], [1, read(hexOf(value < middle ? "orange" : "blue"))]], Math.abs(value - middle) / far);
}

/** How well one can be read on the other, from 1 to 21. */
function contrast(one: Colour, other: Colour): number {
  const [light, dark] = [brightness(one), brightness(other)].sort((a, b) => b - a) as [number, number];
  return (light + 0.05) / (dark + 0.05);
}

/** How bright a colour is to the eye, from 0 to 1. */
function brightness(colour: Colour): number {
  const [red, green, blue] = colour.map((part) => {
    const share = part / 255;
    return share <= 0.03928 ? share / 12.92 : ((share + 0.055) / 1.055) ** 2.4;
  }) as Colour;
  return 0.2126 * red + 0.7152 * green + 0.0722 * blue;
}
