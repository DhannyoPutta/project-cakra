// The colours of a chart: those of the theme by their names, any that a person chose, and those
// that change with an amount.

import { contrast, mix, read, write, type Colour } from "../../colour.ts";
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

/** Where on the way it is, from 0 to 1, and its colour. */
type Stop = [at: number, colour: Colour];

const MIDDLE = Number.parseFloat(theme.shapes.amountMain) / 100;

const main = (): Stop[] => [[0, read(theme.colours.amountLow)], [MIDDLE, read(theme.colours.amountMain)], [1, read(theme.colours.amountHigh)]];
const wrong = (): Stop[] => [[0, read(theme.colours.amountWrongLow)], [1, read(theme.colours.amountWrong)]];
/** From close to the card, over the colour, to one of the same kind that is far from the card. */
const rampOf = (paint: Paint): Stop[] => {
  const own = read(hexOf(paint));
  return [[0, mix(read(theme.colours.card), own, 0.12)], [MIDDLE, own], [1, mix(own, read(theme.colours.amountEnd), 0.55)]];
};

/** A colour on the way from one to the other. */
export const paintBetween = (one: Paint, other: Paint, share: number) => write(mix(read(hexOf(one)), read(hexOf(other)), share));

/** From the card itself to the full colour. */
export const strongAs = (paint: Paint, share: number) => paintBetween(theme.colours.card, paint, share);
/** Behind words of a card, so calm that one still reads them. */
export const softOf = (paint: Paint) => paintBetween(theme.colours.card, paint, 0.27);

const inkFor = (colour: Colour) => {
  const { onLight, onDark } = theme.colours;
  return contrast(colour, read(onLight)) > contrast(colour, read(onDark)) ? onLight : onDark;
};
/** Words that are easy to read on this colour. */
export const inkOn = (paint: Paint) => inkFor(read(hexOf(paint)));

function along(stops: Stop[], share: number): { fill: string; ink: string } {
  const at = Math.max(0, Math.min(1, share));
  const next = Math.max(1, stops.findIndex(([place]) => place >= at));
  const [[from, one], [to, other]] = [stops[next - 1]!, stops[next]!];
  const colour = mix(one, other, (at - from) / (to - from));
  return { fill: write(colour), ink: inkFor(colour) };
}

/** From little to much, `share` from 0 to 1. `own` is a colour that somebody chose for it. */
export const amountOf = (tone: "main" | "wrong", share: number, own?: Paint) =>
  along(own !== undefined ? rampOf(own) : tone === "wrong" ? wrong() : main(), share);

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
  return along([[0, read(theme.colours.amountNone)], [1, read(hexOf(value < middle ? "orange" : "blue"))]], Math.abs(value - middle) / far);
}
