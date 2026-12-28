// One card for each ready-made part, with data where the answers are known.

/** What must be shown as it is. As HTML, it would set `window.isHtml` and be an element. */
export const HOSTILE = `<img src="x" onerror="window.isHtml = 1"><from-project>bold</from-project>`;

/** A table of the project, as rows of words. */
const table = (names: string, rows: (string | number)[][]) => `${names}\n${rows.map((row) => row.map(quoted).join()).join("\n")}\n`;
const quoted = (cell: string | number) => (typeof cell === "string" ? `"${cell.replaceAll('"', '""')}"` : cell);
const times = <T,>(many: number, one: T): T[] => Array.from({ length: many }, () => one);

export type Example = {
  title: string;
  show: string;
  about: string;
  now: string;
  /** Where the pointer goes, as a part of how wide and how high the chart is, and what the box says. */
  points: [across: number, down: number, says: string][];
};

export const EXAMPLES: Example[] = [
  {
    title: "Histogram",
    show: `{ part = "histogram", from = "visits", of = "minutes", bins = 4 }`,
    about: "minutes, 10 rows",
    now: "Median 3Smallest 0Largest 8",
    points: [
      [0.05, 0.2, "minutes 0 to 2Rows4 of 10Share of all40%"],
      [0.8, 0.5, "minutes 6 to 8Rows1 of 10Share of all10%"],
    ],
  },
  {
    title: "Whole numbers",
    show: `{ part = "histogram", from = "visits", of = "guests" }`,
    about: "guests, 10 rows",
    now: "Median 2Smallest 1Largest 3",
    points: [[0.05, 0.5, "guests 1Rows4 of 10Share of all40%"]],
  },
  {
    title: "Confusion matrix",
    show: `{ part = "confusion_matrix", from = "guesses", truth = "drink", predicted = "guess" }`,
    about: "drink against guess, 12 rows",
    now: "Right 9 of 12 (75%)",
    points: [
      [0.98, 0.96, "Tea, and predicted soRows3 of 4Share of row75%"],
      [0.6, 0.96, `Tea, but predicted ${HOSTILE}Rows1 of 4Share of row25%`],
    ],
  },
];

export const CHARTS: Record<string, string> = {
  "cakrawala.toml": `[project]
name = "charts"
format = 1

[nodes.visits]
data = "visits.csv"

[nodes.guesses]
data = "guesses.csv"
`,
  "visits.csv": table("minutes,guests", [
    [0, 1], [0.5, 1], [1, 1], [1.5, 1], [2.5, 2], [3.5, 2], [4, 2], [5, 3], [5.5, 3], [8, 3],
  ]),
  "guesses.csv": table("drink,guess", [
    ...times(6, [HOSTILE, HOSTILE]), ...times(2, [HOSTILE, "Tea"]), ...times(3, ["Tea", "Tea"]), ["Tea", HOSTILE],
  ]),
  "views/all.toml": EXAMPLES.map(({ title, show }) => `[[card]]\ntitle = "${title}"\nshow = ${show}\n`).join("\n"),
};
