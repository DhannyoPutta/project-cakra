// Draws a terminal. The only file that knows xterm.js, so that it can be replaced in one
// place, as with React (D34).

import "@xterm/xterm/css/xterm.css";
import { FitAddon } from "@xterm/addon-fit";
import { WebglAddon } from "@xterm/addon-webgl";
import { Terminal } from "@xterm/xterm";
import { theme } from "../theme.ts";
import { handOf, isAnswer, type Size } from "./shell.ts";

export type Screen = ReturnType<typeof draw>;

type Hands = {
  /** What the user typed, or what a program asked the terminal. */
  type: (text: string) => void;
  /** The keyboard goes somewhere else. */
  leave: () => void;
};

/** Programs can ask for these colours, and set them before. So a text that someone only looks
 * at could decide what the answer is, and the shell takes that for something typed. */
const COLOURS = [4, 10, 11, 12];

const IS_MAC = /^Mac/.test(navigator.platform);

/** So many lines can be scrolled back. */
const LINES = 5000;

/** So many bytes may wait to be drawn. More would make Ctrl-C seem slow. */
const FLOOD = 128 * 1024;

export function draw({ type, leave }: Hands) {
  const place = document.createElement("div");
  place.className = "screen";
  const terminal = new Terminal({
    fontFamily: theme.fonts.code,
    fontSize: parseFloat(theme.fonts.calm),
    theme: theme.terminal,
    scrollback: LINES,
    // What a program prints can say that some words are a link, and where it goes. Nobody
    // sees that before the click, so a click does nothing.
    linkHandler: { activate: () => {} },
  });
  const fit = new FitAddon();
  terminal.loadAddon(fit);
  const styles = mirror(place);
  let webgl: WebglAddon | null = null;
  let isQuiet = false;
  let waiting = 0;
  terminal.onData((text) => {
    // Someone can type while old text is drawn, and that has to arrive.
    if (!(isQuiet && isAnswer(text))) type(text);
  });
  for (const colour of COLOURS)
    terminal.parser.registerOscHandler(colour, (words) => words.split(";").includes("?"));
  // Then the next Ctrl-C is for the program again.
  place.addEventListener("copy", () => terminal.clearSelection());
  terminal.attachCustomKeyEventHandler((event) => {
    if (event.key === "F6") {
      if (event.type === "keydown") leave();
      event.preventDefault();
      return false;
    }
    // The browser does both of them itself when the terminal leaves the key alone.
    const hand = handOf(event, IS_MAC);
    return !(hand === "paste" || (hand === "copy" && terminal.hasSelection()));
  });
  return {
    place,
    /** Once it is on the page. */
    attach() {
      if (!terminal.element) {
        terminal.open(place);
        terminal.textarea!.setAttribute("aria-label", "Terminal. F6 leaves it");
      }
      try {
        // Browsers have only a few of these, so each is given back when nobody sees it.
        const one = new WebglAddon();
        one.onContextLoss(() => one.dispose());
        terminal.loadAddon(one);
        webgl = one;
      } catch {
        // Then it draws with elements, only without some of the colours.
      }
    },
    detach() {
      webgl?.dispose();
      webgl = null;
      place.remove();
    },
    fit(): Size {
      fit.fit();
      return { columns: Math.min(terminal.cols, 1000), rows: Math.min(terminal.rows, 1000) };
    },
    /** Ends at once, or in a flood when this is drawn. Programs ask the terminal things, such as
     * where the cursor is. What `isPast` was answered then, or it is too late for it, so the
     * answers are kept back. The shell would take them for something typed. */
    write(bytes: Uint8Array, isStart: boolean, isPast: boolean): Promise<void> {
      // Others may still wait to be drawn, so this has its turn after them.
      terminal.write("", () => {
        if (isStart) terminal.reset();
        isQuiet = isPast;
      });
      waiting += bytes.length;
      return new Promise((done) => {
        terminal.write(bytes, () => {
          waiting -= bytes.length;
          isQuiet = false;
          done();
        });
        if (waiting < FLOOD) done();
      });
    },
    /** Something from the board and not from the shell. */
    say(words: string) {
      terminal.write(`\r\n\x1b[0;90m${words}\x1b[0m\r\n`);
    },
    focus: () => terminal.focus(),
    end() {
      webgl?.dispose();
      terminal.dispose();
      styles.end();
      place.remove();
    },
  };
}

/** The page may only use its own styles, so the browser ignores the ones that xterm.js adds.
 * This puts the same text where a script may put it. */
function mirror(place: HTMLElement) {
  const known = new Map<HTMLStyleElement, { sheet: CSSStyleSheet; text: string }>();
  const drop = (gone: CSSStyleSheet) => {
    document.adoptedStyleSheets = document.adoptedStyleSheets.filter((sheet) => sheet !== gone);
  };
  const look = () => {
    const now = new Set(place.querySelectorAll("style"));
    for (const [element, { sheet }] of known) {
      if (now.has(element)) continue;
      drop(sheet);
      known.delete(element);
    }
    for (const element of now) {
      let one = known.get(element);
      if (!one) {
        one = { sheet: new CSSStyleSheet(), text: "" };
        known.set(element, one);
        document.adoptedStyleSheets = [...document.adoptedStyleSheets, one.sheet];
      }
      const text = element.textContent;
      if (one.text === text) continue;
      one.text = text;
      one.sheet.replaceSync(text);
    }
  };
  const observer = new MutationObserver(look);
  observer.observe(place, { childList: true, subtree: true, characterData: true });
  return {
    end() {
      observer.disconnect();
      for (const { sheet } of known.values()) drop(sheet);
    },
  };
}
