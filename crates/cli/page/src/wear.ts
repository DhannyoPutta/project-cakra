// Which theme shows, and what is behind the cards. The user chooses both, and the server keeps it
// (`crates/cli/src/board/look.rs`).

import { contrast, mix, read, write, type Colour } from "./colour.ts";
import { useSyncExternalStore } from "./react.ts";
import { theme, type Canvas, type Theme } from "./theme.ts";
import { dark } from "./themes/dark.ts";
import { light } from "./themes/light.ts";

export const themes = { dark, light } as const satisfies Record<string, Theme>;
export type Side = keyof typeof themes;

export type Looks = {
  theme: Side | "computer";
  /** Behind the cards in each theme: one of its `canvases`, or an own colour as `#rrggbb`. */
  canvas: { readonly [side in Side]: string };
};

const isOwn = (canvas: string) => /^#[0-9a-f]{6}$/i.test(canvas);
const firstOf = (side: Side) => Object.keys(themes[side].canvases)[0]!;

/** What the server wrote on the page. What is missing or not known any more is as at first. */
export function readLooks(said: { readonly [name: string]: string | undefined }): Looks {
  const canvasOf = (side: Side) => {
    const canvas = said[side] ?? "";
    return isOwn(canvas) || Object.hasOwn(themes[side].canvases, canvas) ? canvas : firstOf(side);
  };
  const { theme = "" } = said;
  return {
    theme: theme === "light" || theme === "computer" ? theme : "dark",
    canvas: { dark: canvasOf("dark"), light: canvasOf("light") },
  };
}

/** The grid and the lines for an own colour, lighter or darker than it, whatever is easier to see. */
export function canvasOn(back: string): Canvas {
  const under = read(back);
  const end = endOn(under);
  const away = (share: number) => write(mix(under, end, share));
  return {
    back, gridFine: away(0.06), gridStrong: away(0.14), edge: away(0.2),
    wire: write(seenOn(under, mix(under, end, 0.3), LINE)),
  };
}

/** So much contrast needs a line, and so much a word. */
const [LINE, WORD] = [3, 4.5];

const [BLACK, WHITE]: [Colour, Colour] = [[0, 0, 0], [255, 255, 255]];
const endOn = (under: Colour) => (contrast(under, BLACK) > contrast(under, WHITE) ? BLACK : WHITE);

/** This colour, or the one closest to it that is easy to see there. */
function seenOn(under: Colour, colour: Colour, least: number): Colour {
  const end = endOn(under);
  const all = Array.from({ length: 21 }, (_, i) => mix(colour, end, i / 20));
  return all.find((one) => contrast(one, under) >= least) ?? end;
}

/** What is drawn on the canvas itself, with the words and the lines that are chosen. */
export function canvasIn(side: Side, name: string) {
  const { canvases, colours }: Theme = themes[side];
  const canvas = canvases[name] ?? canvasOn(name);
  const on = (colour: string, least: number) => write(seenOn(read(canvas.back), read(colour), least));
  return {
    ...canvas,
    soft: on(colours.soft, WORD),
    text: on(colours.text, WORD),
    main: on(colours.main, LINE),
    note: on(colours.note, WORD),
  };
}

let looks = readLooks({});
const told = new Set<() => void>();

const isLight = () => matchMedia("(prefers-color-scheme: light)");
export const sideOf = ({ theme }: Looks): Side => (theme !== "computer" ? theme : isLight().matches ? "light" : "dark");

/** Makes the look known to the styles, as `--colours-page` and so on, and to who asked for it. */
export function wear(next: Looks): void {
  looks = next;
  const side = sideOf(looks);
  theme.colours = themes[side].colours;
  theme.terminal = themes[side].terminal;
  const canvas = canvasIn(side, looks.canvas[side]);
  const { colours, fonts, gaps, heights, shapes } = theme;
  for (const [group, all] of Object.entries({ colours, fonts, gaps, heights, shapes, canvas })) {
    for (const [name, value] of Object.entries(all)) document.documentElement.style.setProperty(`--${group}-${name}`, value);
  }
  for (const tell of told) tell();
}

/** Wears it, and goes along when the computer changes between light and dark. */
export function begin(first: Looks): void {
  wear(first);
  isLight().addEventListener("change", () => looks.theme === "computer" && wear({ ...looks }));
}

/** Calls `tell` after each change, until the answer is called. */
export function onChange(tell: () => void): () => void {
  told.add(tell);
  return () => void told.delete(tell);
}

export const useLooks = () => useSyncExternalStore(onChange, () => looks);
/** For what works out colours itself. It changes with the theme and not with the canvas. */
export const useColours = () => useSyncExternalStore(onChange, () => theme.colours);
