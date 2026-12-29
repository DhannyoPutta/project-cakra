// Works with colours that are written as `#rrggbb`.

export type Colour = [red: number, green: number, blue: number];

export const read = (hex: string) => [1, 3, 5].map((at) => Number.parseInt(hex.slice(at, at + 2), 16)) as Colour;
export const write = (colour: Colour) => `#${colour.map((part) => part.toString(16).padStart(2, "0")).join("")}`;
export const mix = (one: Colour, other: Colour, share: number) => one.map((part, i) => Math.round(part + (other[i]! - part) * share)) as Colour;

/** How well one can be read on the other, from 1 to 21. */
export function contrast(one: Colour, other: Colour): number {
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
