// The colours of a chart that change with an amount. The ends come from the theme.

import { theme } from "../../theme.ts";
import type { Hue } from "./figure.ts";

export const hueOf: Record<Hue, string> = {
  blue: "var(--colours-seriesBlue)",
  orange: "var(--colours-seriesOrange)",
  teal: "var(--colours-seriesTeal)",
  purple: "var(--colours-seriesPurple)",
  grey: "var(--colours-seriesGrey)",
};

type Colour = [number, number, number];

const { amountLow, amountMain, amountHigh, amountWrongLow, amountWrong, onLight, onDark } = theme.colours;

const MIDDLE = Number.parseFloat(theme.shapes.amountMain) / 100;

const read = (hex: string) => [1, 3, 5].map((at) => Number.parseInt(hex.slice(at, at + 2), 16)) as Colour;
const mix = (one: Colour, other: Colour, share: number) => one.map((part, i) => Math.round(part + (other[i]! - part) * share)) as Colour;
const write = (colour: Colour) => `#${colour.map((part) => part.toString(16).padStart(2, "0")).join("")}`;

/** From dark to light, `share` from 0 to 1. */
export function amountOf(tone: "main" | "wrong", share: number): { fill: string; ink: string } {
  const at = Math.max(0, Math.min(1, share));
  const colour = tone === "wrong"
    ? mix(read(amountWrongLow), read(amountWrong), at)
    : at < MIDDLE
      ? mix(read(amountLow), read(amountMain), at / MIDDLE)
      : mix(read(amountMain), read(amountHigh), (at - MIDDLE) / (1 - MIDDLE));
  return { fill: write(colour), ink: contrast(colour, read(onLight)) > contrast(colour, read(onDark)) ? onLight : onDark };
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
