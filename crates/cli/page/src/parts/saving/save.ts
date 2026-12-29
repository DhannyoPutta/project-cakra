// Gives a card with a chart to the user as a file. It is made here, so nothing leaves the computer.

import type { Figure } from "../chart/figure.ts";
import { drawingOf } from "./drawing.ts";
import { numbersOf } from "./numbers.ts";

export const WAYS = [
  { way: "picture", words: "Save as picture (PNG)" },
  { way: "drawing", words: "Save as drawing (SVG)" },
  { way: "numbers", words: "Save its numbers (CSV)" },
] as const;
export type Way = (typeof WAYS)[number]["way"];

/** So many pixels of the file for one of the page, so that it is sharp in print too. */
const SHARP = 3;

/** The chart that each place shows. Gone with the place. */
const shown = new WeakMap<Element, Figure>();
export const showing = (place: Element, figure: Figure) => void shown.set(place, figure);

/** Nothing if it was saved, or why not. */
export async function save(card: HTMLElement, title: string, way: Way): Promise<string | null> {
  const name = nameOf(title);
  if (way === "numbers") {
    const figure = shown.get(card.querySelector(".part-figure") ?? card);
    const numbers = figure ? numbersOf(figure) : null;
    if (numbers === null) return "This card has no numbers to save.";
    // Without the mark at the beginning, some programs read other letters than there are.
    give(new Blob(["\uFEFF", numbers], { type: "text/csv" }), `${name}.csv`);
    return null;
  }
  const { svg, width, height } = drawingOf(card);
  const drawing = new Blob([svg], { type: "image/svg+xml" });
  if (way === "drawing") give(drawing, `${name}.svg`);
  else {
    const picture = await pixels(drawing, width, height);
    if (picture === null) return "The browser could not make a picture of it. Save it as a drawing instead.";
    give(picture, `${name}.png`);
  }
  return null;
}

async function pixels(drawing: Blob, width: number, height: number): Promise<Blob | null> {
  const address = URL.createObjectURL(drawing);
  try {
    const image = new Image();
    image.src = address;
    await image.decode();
    const canvas = document.createElement("canvas");
    [canvas.width, canvas.height] = [Math.round(width * SHARP), Math.round(height * SHARP)];
    canvas.getContext("2d")!.drawImage(image, 0, 0, canvas.width, canvas.height);
    return await new Promise((done) => canvas.toBlob(done));
  } catch {
    return null;
  } finally {
    URL.revokeObjectURL(address);
  }
}

function give(file: Blob, name: string): void {
  const link = document.createElement("a");
  [link.href, link.download] = [URL.createObjectURL(file), name];
  link.click();
  // It is read a moment later.
  setTimeout(() => URL.revokeObjectURL(link.href), 60_000);
}

/** One that every system can write. */
export const nameOf = (title: string) =>
  title.normalize("NFC").replace(/[^\p{L}\p{N}]+/gu, "-").replace(/^-+|-+$/g, "").slice(0, 60).toLowerCase() || "chart";
