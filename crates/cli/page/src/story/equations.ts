// Draws equations. The only file that knows KaTeX, so that it can be replaced in one place, as
// with React (D34).

import "katex/dist/katex.css";
import katex from "katex";
import { theme } from "../theme.ts";

/** Its letters, as `data:` addresses by the names of their files. */
const LETTERS: Record<string, string> = import.meta.glob("/node_modules/katex/dist/fonts/*.woff2", {
  query: "?inline",
  import: "default",
  eager: true,
});

/** A longer one could hold up the page. */
const LONGEST = 2000;

/** What gives a new command a meaning. A short text could then stand for a huge one, and
 * drawing that would hold up the page for minutes. */
const DEFINING = /^\\(def|gdef|edef|xdef|let|futurelet|global|long|newcommand|renewcommand|providecommand)$/;

/** How large a story can make something, in letters. */
const LARGEST = 30;

let areLettersThere = false;

/** From what is in the page already, so it loads nothing and needs no right to. */
function bringLetters(): void {
  if (areLettersThere) return;
  areLettersThere = true;
  for (const [file, address] of Object.entries(LETTERS)) {
    const [family, look] = file.slice(file.lastIndexOf("/") + 1, -".woff2".length).split("-") as [string, string];
    const bytes = Uint8Array.from(atob(address.slice(address.indexOf(",") + 1)), (letter) => letter.charCodeAt(0));
    const letters = new FontFace(family, bytes, {
      weight: look.includes("Bold") ? "bold" : "normal",
      style: look.includes("Italic") ? "italic" : "normal",
    });
    document.fonts.add(letters);
  }
}

/** Draws it there, or gives what is wrong with it. What was there goes. */
export function drawEquation(place: HTMLElement, text: string, isBlock: boolean): string | null {
  place.replaceChildren();
  if (text.length > LONGEST) return "it is too long";
  const defining = text.match(/\\([a-zA-Z@]+|[^])/g)?.find((command) => DEFINING.test(command));
  if (defining) return `${defining} cannot be used here`;
  bringLetters();
  try {
    katex.render(text, place, {
      displayMode: isBlock,
      // Then no equation has a link or a picture, or gives a name to a part of the page.
      trust: false,
      maxSize: LARGEST,
      strict: "ignore",
      errorColor: theme.colours.extreme,
    });
    return null;
  } catch (error) {
    place.replaceChildren();
    return whatIsWrong(error);
  }
}

function whatIsWrong(error: unknown): string {
  // Something inside of something, and so on, too many times.
  if (error instanceof RangeError) return "it is too deep";
  const words = error instanceof katex.ParseError ? error.rawMessage : String(error);
  const unknown = /^Undefined control sequence: (\\.+)$/.exec(words);
  if (unknown) return `${unknown[1]} is not known`;
  if (words.startsWith("Too many expansions")) return "it is too long";
  if (/'EOF'|end of input/i.test(words)) return "something is missing at its end, such as a }";
  return words.replace(/\.$/, "");
}
