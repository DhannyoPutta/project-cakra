// The look of the board: every font, shape and icon, and the colours of the theme that shows now
// (`themes/`). The parts take them from here and write none of their own (a test checks that), so
// a skin can change all of them.

import { dark } from "./themes/dark.ts";

/** The name of each colour, and what it is in one theme. */
export type Colours = { readonly [name in keyof typeof dark.colours]: string };
/** What is behind the cards, and what is drawn on it. */
export type Canvas = { readonly [name in "back" | "gridFine" | "gridStrong" | "wire" | "edge"]: string };
export type Theme = {
  readonly colours: Colours;
  readonly terminal: { readonly [name in keyof typeof dark.terminal]: string };
  readonly canvases: { readonly [name: string]: Canvas };
};

export const theme = {
  // Those of the theme that shows now. `wear.ts` changes them, so nobody keeps one of them.
  colours: dark.colours as Colours,
  terminal: dark.terminal as Theme["terminal"],
  fonts: {
    text: "system-ui, sans-serif",
    code: "ui-monospace, 'Cascadia Mono', Consolas, 'DejaVu Sans Mono', monospace",
    size: "14px",
    name: "13.5px",
    point: "12.5px",
    small: "12.5px",
    // What explains, and what is on buttons.
    calm: "13px",
    look: "16px",
    title: "15px",
    // The largest one in a story.
    heading: "17px",
    tag: "12.5px",
    // From one line to the next, for calm and for small words.
    line: "20px",
    lineSmall: "18px",
    strong: "600",
    medium: "500",
    plain: "400",
  },
  // The room between things. There are no others.
  gaps: {
    xs: "4px",
    s: "8px",
    m: "12px",
    l: "16px",
    xl: "24px",
    xxl: "32px",
  },
  // How high things are that stand in a row.
  heights: {
    // Buttons and fields, and the same in tight rows.
    row: "30px",
    low: "24px",
    // One line of a list or menu.
    item: "28px",
    // A name with its tabs.
    bar: "38px",
  },
  shapes: {
    round: "6px",
    roundPanel: "8px",
    roundWell: "3px",
    // The bars of a chart, and a line that fills up.
    roundBar: "2px",
    roundTrack: "4px",
    line: "1px",
    lineChosen: "2px",
    lineWire: "2px",
    // One that was clicked.
    lineWirePicked: "3.5px",
    // How strong the others are while a card is chosen.
    calmWire: "0.2",
    /** Around a word on a wire. */
    lineRim: "5px",
    lineSign: "1.3px",
    // In the line of a value on a card. As thin as a sign of 16 that is 11 wide.
    lineSignSmall: "0.89px",
    focus: "2px",
    dash: "5 4",
    // A line that marks one place in a chart, such as the middle.
    lineRule: "1.3px",
    dashRule: "4 3",
    // The same for a thick line.
    dashLong: "7 4",
    // How far the main one of the colours for amounts is on the way from the weakest to the strongest.
    amountMain: "60%",
    // From the box of a box plot to the last number near it.
    lineWhisker: "1.5px",
    // The line of weights, and the mark of a step on it.
    lineScale: "2px",
    mark: "9px",
    lineMark: "2px",
    // In the small picture of a part, which is 90 wide.
    linePicture: "1.4px",
    lineSeries: "1.8px",
    point: "5px",
    // In a very small chart.
    pointSmall: "3.8px",
    roundMark: "50%",
    roundButton: "6px",
    roundTag: "3px",
    // One line of a list or menu, within its panel.
    roundItem: "4px",
    roundSwitch: "9px",
    // On the left of a message, in the colour that says what kind it is.
    lineMessage: "3px",
  },
  // In the middle of a wire, pointing where the data goes.
  arrow: { length: 6, width: 10 },
  // How large the few words on a card are while the board is far away, on the board itself. A name
  // that is too long gets smaller first, and is cut only if it does not fit as `least` either.
  simple: { name: 38, title: 32, word: 28, least: 24 },
  // Drawn in a square of 14, only with relative (small) letters, because a card puts the
  // start in front. `solid` is filled, `line` is cut out of it.
  icons: {
    table: { solid: "m1.5 2h11v10h-11z", line: "m1.5 6h11m-7 0v6" },
    value: { solid: "m2.6 7a4.4 4.4 0 1 0 8.8 0a4.4 4.4 0 1 0-8.8 0z", line: "" },
    file: { solid: "m2.6 1.3h5.7l3.1 3.1v8.3h-8.8z", line: "" },
  },
  // On buttons, as lines in a square of 16.
  signs: {
    toLeft: "m3 2.5h10q1.5 0 1.5 1.5v8q0 1.5-1.5 1.5h-10q-1.5 0-1.5-1.5v-8q0-1.5 1.5-1.5zm3 0v11",
    toTop: "m3 2.5h10q1.5 0 1.5 1.5v8q0 1.5-1.5 1.5h-10q-1.5 0-1.5-1.5v-8q0-1.5 1.5-1.5zm-1.5 4h13",
    // Three dots.
    more: "m2.8 8a.7 .7 0 1 0 1.4 0a.7 .7 0 1 0-1.4 0zm4.5 0a.7 .7 0 1 0 1.4 0a.7 .7 0 1 0-1.4 0zm4.5 0a.7 .7 0 1 0 1.4 0a.7 .7 0 1 0-1.4 0z",
    toRight: "m3 2.5h10q1.5 0 1.5 1.5v8q0 1.5-1.5 1.5h-10q-1.5 0-1.5-1.5v-8q0-1.5 1.5-1.5zm7 0v11",
    toBottom: "m3 2.5h10q1.5 0 1.5 1.5v8q0 1.5-1.5 1.5h-10q-1.5 0-1.5-1.5v-8q0-1.5 1.5-1.5zm-1.5 7h13",
    close: "m4.5 4.5l7 7m0-7l-7 7",
    add: "m8 3v10m-5-5h10",
    // Light and dark, for how the board looks.
    looks: "m2 8a6 6 0 1 0 12 0a6 6 0 1 0-12 0zm6-6v12m2-11.6v11.2m2-9.7v8.2",
    // For what is kept for good.
    star: "m8 1.8l1.9 3.9l4.3 .6l-3.1 3l.7 4.3l-3.8 -2l-3.8 2l.7 -4.3l-3.1 -3l4.3 -.6z",
    hide: "m3.5 6l4.5 4.5l4.5-4.5",
    show: "m3.5 10l4.5-4.5l4.5 4.5",
    // What opens with a click.
    forward: "m6 3.5l4.5 4.5l-4.5 4.5",
    back: "m10 3.5l-4.5 4.5l4.5 4.5",
    // Beside a number.
    less: "m12 2.5v11l-9-5.5z",
    greater: "m4 2.5v11l9-5.5z",
    search: "m2.5 7a4.5 4.5 0 1 0 9 0a4.5 4.5 0 1 0-9 0zm8 3.5l3.5 3.5",
    tick: "m3 8.5l3.4 3.4l6.6-7.6",
    // Some of several are ticked.
    some: "m3.5 8h9",
    // Beside the name of a column.
    filter: "m2 3h12l-4.7 5.6v4.6l-2.6-1.4v-3.2z",
  },
};
