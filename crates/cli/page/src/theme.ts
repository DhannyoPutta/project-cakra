// The look of the board: every colour, font, shape and icon. The parts take them from here
// and write none of their own (a test checks that), so a skin can change all of them.
//
// It is only data and no code, so that a skin can later be a file from somebody else.

export const theme = {
  colours: {
    // What the browser draws itself, such as scroll bars: `dark` or `light`.
    scheme: "dark",
    page: "#282828",
    panel: "#181818",
    card: "#212121",
    edge: "#363636",
    // Between the rows of a table.
    rowEdge: "#262626",
    // How a story begins, on the board.
    story: "#2b2b2b",
    well: "#1a1a1a",
    gridFine: "#222222",
    gridStrong: "#303030",
    text: "#d2d2d2",
    soft: "#a3a3a3",
    wire: "#6a6a6a",
    // Data, and what is chosen.
    main: "#3987e5",
    // Where the panel goes when it is let go.
    target: "#3987e522",
    // Text on it.
    onMain: "#0c1420",
    mainHover: "#4b95ee",
    // Behind what is picked in a list or a row of choices.
    picked: "#3987e533",
    // A button that cannot be used now, and its words.
    off: "#333333",
    onOff: "#8a8a8a",
    // The same for a field.
    fieldOff: "#242424",
    // Around a box to tick, so that it is easy to see while it is empty.
    boxEdge: "#7a7a7a",
    // What moves in a switch.
    knob: "#f0f0f0",
    // In an empty field, what belongs there.
    hint: "#8f8f8f",
    // Under the pointer.
    hover: "#2a2a2a",
    // The same on the page itself.
    tabHover: "#323232",
    // Under what lies above the rest.
    shadow: "#00000088",
    // These have a meaning, the same on every screen.
    light: "#4fae62",
    medium: "#5b9dec",
    heavy: "#e8794c",
    extreme: "#e5554f",
    note: "#e0b93f",
    // Words that can be pressed, under the pointer.
    linkHover: "#82b5f2",
    // A sentence about something wrong. Lighter than its edge, so that small letters are easy to read.
    wrong: "#f07a75",
    // In a line that starts a program: which one, and its options.
    command: "#55b8b8",
    option: "#b98ae0",
    // In the code of a step. Calm ones, because a grade is never meant.
    codeWord: "#5b9dec",
    codeText: "#4fae62",
    codeNumber: "#b98ae0",
    lineNumber: "#6a6a6a",
    // A line that only one of two versions has.
    differs: "#e0b93f22",
    // Two versions below each other: what is only in the older one, and only in the newer one.
    lineGone: "#3a2020",
    lineNew: "#1d3324",
    // Behind pages that a step made, which mostly expect white.
    paper: "#ffffff",
    // What a chart draws. Apart from each other for every kind of eye, on a card.
    seriesBlue: "#3987e5",
    seriesOrange: "#e8794c",
    seriesTeal: "#1f9e8f",
    seriesPurple: "#a04a9c",
    seriesGrey: "#8a8a8a",
    // What is there, so calm that what is missing stands out.
    seriesCalm: "#33465e",
    // An amount in a chart, from little to much, and the same for what is wrong. With six digits,
    // because the colours between them are worked out.
    amountLow: "#242e3e",
    amountMain: "#3987e5",
    amountHigh: "#a8cdfa",
    amountWrongLow: "#2a2522",
    amountWrong: "#e8794c",
    // The same between less and more than nothing.
    amountNone: "#383838",
    // Words on a light and on a dark one of these. With pure black and white, one of the two can be
    // read on every colour.
    onLight: "#000000",
    onDark: "#ffffff",
    // Whether a number went up or down. Neither is good or bad.
    change: "#5b9dec",
    // What is still missing to a goal.
    track: "#3a3a3a",
    // Behind the values beside the pointer.
    tip: "#262626",
    tag: "#262626",
    tagEdge: "#5a5a5a",
    // Behind the name of a step beside its tabs, so that nobody takes it for one of them. With
    // `transparent` it has no edge, or nothing behind it.
    title: "#262626",
    titleEdge: "#5a5a5a",
  },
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
  // What programs in the terminal call by these names. Those with a meaning look the same as
  // on the cards.
  terminal: {
    background: "#181818",
    foreground: "#d2d2d2",
    cursor: "#d2d2d2",
    selectionBackground: "#3987e566",
    black: "#262626",
    red: "#e5554f",
    green: "#4fae62",
    yellow: "#e0b93f",
    blue: "#5b9dec",
    magenta: "#b98ae0",
    cyan: "#55b8b8",
    white: "#d2d2d2",
    brightBlack: "#8a8a8a",
    brightRed: "#f07a75",
    brightGreen: "#72c783",
    brightYellow: "#eccb66",
    brightBlue: "#82b5f2",
    brightMagenta: "#cda8eb",
    brightCyan: "#7dd0d0",
    brightWhite: "#ffffff",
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
} as const;

/** Makes the theme known to the styles, as `--colours-page` and so on. */
export function dress(place: HTMLElement): void {
  for (const group of ["colours", "fonts", "gaps", "heights", "shapes"] as const) {
    for (const [name, value] of Object.entries(theme[group])) {
      place.style.setProperty(`--${group}-${name}`, value);
    }
  }
}
