// Marked words of a text and marked places in an image: what the pointer finds, and how somebody
// wants them to look. Knows nothing of the page.

import { cssOf } from "./colours.ts";
import type { Image, ImagePlace, Images, Label, MarkedText, Series } from "./figure.ts";
import type { Look } from "./look.ts";
import type { Told } from "./plot.ts";
import { keyOf, type Key } from "./sheet.ts";
import { numberWords, rowsOf, valueWords } from "./words.ts";

/** The longest words above what a mark says. */
const LONGEST = 60;
const short = (words: string) => (words.length > LONGEST ? `${words.slice(0, LONGEST).trimEnd()}…` : words);

const rowsOfMark = ({ series, said }: Label, all: { series: Series[]; kind: string }) => [
  ...(all.kind === "" ? [] : [{ name: all.kind, words: all.series[series]!.name, colour: cssOf(all.series[series]!.colour) }]),
  ...said.flatMap((one) => rowsOf(one)),
];

export const keysOfText = ({ pieces }: MarkedText): Key[] => pieces.flatMap(({ mark }, i) => (mark ? [keyOf(i)] : []));

export function tellText(text: MarkedText, key: Key): Told | null {
  const piece = text.pieces[Number(key)];
  return piece?.mark ? { head: short(piece.text), rows: rowsOfMark(piece.mark, text) } : null;
}

/** An image says what it is, unless its marks do. */
export const keysOfImages = ({ images }: Images): Key[] =>
  images.flatMap(({ places, lines = [] }, i) => (lines.length > 0 ? lines.map((_, at) => keyOf(i, at)) : places.length === 0 ? [keyOf(i)] : places.map((_, at) => keyOf(i, at))));

export function tellImages(all: Images, key: Key): Told | null {
  const [index, at] = key.split("-").map(Number) as [number, number?];
  const image = all.images[index];
  if (!image) return null;
  if (at === undefined) {
    const file = image.file !== null && image.file !== image.name ? [{ name: "File", words: image.file }] : [];
    return { head: image.name, rows: [...image.said.flatMap((one) => rowsOf(one)), ...file] };
  }
  const line = image.lines?.[at];
  if (line) return { head: all.series[line.series]!.name, rows: [{ name: "Length", words: lengthWords(all, line.value) }, ...line.said.flatMap((one) => rowsOf(one))] };
  const place = image.places[at];
  if (!place) return null;
  const rows = [...place.said.flatMap((one) => rowsOf(one)), { name: "Size", words: sizeWords(place, all.unit) }];
  return { head: all.series[place.series]!.name, rows };
}

/** `416 µm`. */
export const lengthWords = ({ measure }: Images, value: number) => `${numberWords(value)}${measure ? ` ${measure.unit}` : ""}`;

function sizeWords({ left, top, right, bottom }: ImagePlace, unit: Images["unit"]): string {
  const [wide, high] = [right - left, bottom - top];
  if (unit === "pixels") return `${numberWords(wide)} × ${numberWords(high)} pixels`;
  return `${numberWords(wide * 100)}% × ${numberWords(high * 100)}% of the image`;
}

/** What stands at a mark: `cup 97%`. */
export const tagOf = ({ series, said }: Label, all: Series[]) => [all[series]!.name, ...said.map(({ value }) => valueWords(value))].join(" ");

/** The largest first, so that a small one inside of it can still be found. */
export function inOrder({ places }: Image): { place: ImagePlace; at: number }[] {
  const size = ({ left, top, right, bottom }: ImagePlace) => (right - left) * (bottom - top);
  return places.map((place, at) => ({ place, at })).sort((one, other) => size(other.place) - size(one.place));
}

/** With other names and colours. What is not there ends in `missed`. */
export function styledMarks<F extends MarkedText | Images>(figure: F, { names = {}, colours = {}, legend }: Look, missed: Set<string>): { figure: F; known: string[] } {
  const images = "images" in figure ? figure.images : [];
  // The files are not names that anybody gave.
  const known = [...new Set([...figure.series, ...images.filter(({ places, lines = [] }) => places.length + lines.length === 0)].map(({ name }) => name))];
  for (const name of [...Object.keys(names), ...Object.keys(colours)]) if (!known.includes(name)) missed.add(name);
  const nameOf = (name: string) => (Object.hasOwn(names, name) ? names[name]! : name);
  const series = figure.series.map((one) => ({ ...one, name: nameOf(one.name), ...(Object.hasOwn(colours, one.name) && { colour: colours[one.name]! }) }));
  return {
    known,
    figure: {
      ...figure, series, ...(legend && { legend }),
      ...("images" in figure && { images: images.map((one) => ({ ...one, name: nameOf(one.name) })) }),
    },
  };
}
