// The dark theme, which the board begins with. Only data and no code, so that a theme can later be
// a file from somebody else.

export const dark = {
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
    extreme: "#e75a54",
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
    lineNumber: "#828282",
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
    // Where the strongest amount goes, if somebody chose the colour.
    amountEnd: "#ffffff",
    // Around what is chosen in a chart.
    frame: "#ffffff",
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
  // What programs in the terminal call by these names. Those with a meaning look the same as
  // on the cards.
  terminal: {
    background: "#181818",
    foreground: "#d2d2d2",
    cursor: "#d2d2d2",
    selectionBackground: "#3987e566",
    black: "#262626",
    red: "#e75a54",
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
  // Behind the cards: what one can choose, and the first one is there until somebody does. `wire` and
  // `edge` are the lines between the cards and around each.
  canvases: {
    Charcoal: { back: "#181818", gridFine: "#222222", gridStrong: "#303030", wire: "#6a6a6a", edge: "#363636" },
    Black: { back: "#0b0b0b", gridFine: "#141414", gridStrong: "#1f1f1f", wire: "#727272", edge: "#363636" },
    Grey: { back: "#343434", gridFine: "#3b3b3b", gridStrong: "#464646", wire: "#909090", edge: "#4a4a4a" },
    Navy: { back: "#16202e", gridFine: "#1b2737", gridStrong: "#263448", wire: "#6f8098", edge: "#33425a" },
    Forest: { back: "#15231c", gridFine: "#1a2b23", gridStrong: "#25392f", wire: "#6d8a7c", edge: "#2f473b" },
  },
};
