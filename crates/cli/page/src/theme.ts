// The look of the board: every colour, font, shape and icon. The parts take them from here
// and write none of their own (a test checks that), so a skin can change all of them.
//
// It is only data and no code, so that a skin can later be a file from somebody else.

export const theme = {
  colours: {
    page: "#282828",
    panel: "#181818",
    card: "#212121",
    edge: "#363636",
    well: "#1a1a1a",
    gridFine: "#222222",
    gridStrong: "#303030",
    text: "#d2d2d2",
    soft: "#a3a3a3",
    wire: "#6a6a6a",
    // Data, and what is chosen.
    main: "#3987e5",
    // Text on it.
    onMain: "#0c1420",
    // A button that cannot be used now.
    off: "#333333",
    // These have a meaning, the same on every screen.
    light: "#4fae62",
    medium: "#5b9dec",
    heavy: "#e8794c",
    extreme: "#e5554f",
    note: "#e0b93f",
    // Behind pages that a step made, which mostly expect white.
    paper: "#ffffff",
    tag: "#262626",
    tagEdge: "#5a5a5a",
    // The line of weights, from light to extreme.
    scaleLight: "#212121",
    scaleMedium: "#2a2a2a",
    scaleHeavy: "#343434",
    scaleExtreme: "#404040",
  },
  fonts: {
    text: "system-ui, sans-serif",
    code: "ui-monospace, 'Cascadia Mono', Consolas, 'DejaVu Sans Mono', monospace",
    size: "14px",
    name: "13.5px",
    point: "12.5px",
    small: "12px",
    // What explains, and what is on buttons.
    calm: "13px",
    look: "20px",
    title: "15px",
    tag: "11.5px",
    strong: "600",
    medium: "500",
    plain: "400",
  },
  shapes: {
    round: "6px",
    roundPanel: "8px",
    roundWell: "3px",
    line: "1px",
    lineChosen: "2px",
    lineWire: "2px",
    /** Around a word on a wire. */
    lineRim: "5px",
    focus: "2px",
    dash: "5 4",
    roundButton: "6px",
    roundTag: "3px",
  },
  // In the middle of a wire, pointing where the data goes.
  arrow: { length: 6, width: 10 },
  // Drawn in a square of 14, only with relative (small) letters, because a card puts the
  // start in front. `solid` is filled, `line` is cut out of it.
  icons: {
    table: { solid: "m1.5 2h11v10h-11z", line: "m1.5 6h11m-7 0v6" },
    value: { solid: "m2.6 7a4.4 4.4 0 1 0 8.8 0a4.4 4.4 0 1 0-8.8 0z", line: "" },
    file: { solid: "m2.6 1.3h5.7l3.1 3.1v8.3h-8.8z", line: "" },
  },
} as const;

/** Makes the theme known to the styles, as `--colours-page` and so on. */
export function dress(place: HTMLElement): void {
  for (const group of ["colours", "fonts", "shapes"] as const) {
    for (const [name, value] of Object.entries(theme[group])) {
      place.style.setProperty(`--${group}-${name}`, value);
    }
  }
}
