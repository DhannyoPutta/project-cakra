// The gate of the look: changes that people often make in matplotlib and seaborn, from their own
// tutorials and galleries, chosen before the look was built. Each is made twice, in the file of a
// view and by a Python step, and has to give the same picture.
//
// Two of the 20 are missing. Turned words below the axis (`rotation=45`) are hard to read, and
// `horizontal_bar_chart` has room for long names. Two scales in one chart (`twinx`) can show anything.

import type { Look } from "../../src/parts/chart/look.ts";

export type Change = { title: string; show?: string; draw?: string; look: Look };

const WAIT = `{ part = "bar_chart", from = "visits", by = "day", of = "minutes", take = "average" }`;
const SOLD = `{ part = "line_chart", from = "sold", across = "day", of = "cups", by = "drink" }`;
const BUSY = `{ part = "heatmap", from = "sold", across = "hour", by = "drink", of = "cups", take = "average" }`;

export const CHANGES: Change[] = [
  { title: "1 Height", show: WAIT, look: { height: 240 } },
  { title: "2 Legend on the right", show: SOLD, look: { legend: "right" } },
  { title: "3 Colours of bars", show: WAIT, look: { colours: { Sat: "orange", Sun: "#c58af9" } } },
  { title: "4 Thick line, and one with dashes", show: SOLD, look: { thick: 3, dashes: ["Tea"] } },
  { title: "5 Marks", show: SOLD, look: { marks: { Coffee: "square", Tea: "triangle" } } },
  { title: "6 Name of an axis", show: WAIT, look: { up: { name: "minutes" }, across: { name: "day of the week" } } },
  { title: "7 A note", show: WAIT, look: { notes: [{ across: "Sat", up: 5.8, text: "market" }] } },
  { title: "8 Ends of an axis", show: WAIT, look: { up: { to: 8 } } },
  { title: "9 No lines across", show: WAIT, look: { grid: false } },
  { title: "10 Scale of tens", show: SOLD, look: { up: { scale: "log" } } },
  { title: "11 Own numbers beside it", show: WAIT, look: { up: { ticks: [0, 3, 6] } } },
  { title: "12 Money", show: SOLD, look: { up: { format: "$0,0" } } },
  { title: "13 How days are written", show: SOLD, look: { across: { format: "%d %b", ticks: ["2026-01-05", "2026-01-12", "2026-01-19"] } } },
  { title: "16 Colours for amounts", show: BUSY, look: { amounts: { colour: "teal", below: "purple", middle: 40 } } },
  { title: "17 A line at a value", show: WAIT, look: { lines: [{ at: 5, name: "goal" }] } },
  { title: "18 A shaded range", show: SOLD, look: { areas: [{ across: ["2026-01-08", "2026-01-13"], name: "holidays" }] } },
  { title: "19 Values on bars", show: WAIT, look: { values: true, format: "0.0" } },
  { title: "20 Order", show: WAIT, look: { order: ["Sat", "Sun", "Fri", "Mon"] } },
];

const WAITS = { Mon: 3.6, Tue: 3.8, Wed: 3.7, Thu: 3.6, Fri: 4.4, Sat: 5.8, Sun: 5.2 };
const sold = Array.from({ length: 21 }, (_, i) => {
  const day = `2026-01-${String(i + 1).padStart(2, "0")}`;
  return [`${day},${8 + (i % 7)},Coffee,${40 + ((i * 17) % 60) * 6}`, `${day},${8 + (i % 7)},Tea,${3 + ((i * 11) % 30)}`];
}).flat();

/** As in a file: a table on one line. */
function toml(value: unknown): string {
  if (Array.isArray(value)) return `[${value.map(toml).join(", ")}]`;
  if (typeof value === "object" && value !== null) {
    return `{ ${Object.entries(value).map(([name, one]) => `${name} = ${toml(one)}`).join(", ")} }`;
  }
  return JSON.stringify(value);
}

const card = ({ title, show }: Change, style: string) => `[[card]]\ntitle = "${title}"\nshow = ${show}\n${style}`;
const nameOf = (i: number) => `look${i}`;

export const LOOKS: Record<string, string> = {
  "cakrawala.toml": `[project]
name = "looks"
format = 1

[nodes.visits]
data = "visits.csv"

[nodes.sold]
data = "sold.csv"

[nodes.style]
code = "style.py"
gives = { ${CHANGES.map((_, i) => `${nameOf(i)} = "json"`).join(", ")} }
`,
  "visits.csv": `day,minutes\n${Object.entries(WAITS).flatMap(([day, wait]) => [`${day},${wait - 1}`, `${day},${wait + 1}`]).join("\n")}\n`,
  "sold.csv": `day,hour,drink,cups\n${sold.join("\n")}\n`,
  "style.py": `import json\n\n\ndef run():\n    return json.loads(r'''${JSON.stringify(Object.fromEntries(CHANGES.map(({ look }, i) => [nameOf(i), look])))}''')\n`,
  "pyproject.toml": '[project]\nname = "p"\nversion = "0"\nrequires-python = ">=3.10"\n',
  "uv.lock": 'version = 1\nrevision = 3\nrequires-python = ">=3.10"\n\n[[package]]\nname = "p"\nversion = "0"\nsource = { virtual = "." }\n',
  // Each three times: as usual, from the file and from the step.
  "views/all.toml": CHANGES.map((change, i) => [
    card(change, ""),
    card(change, `[card.style]\n${Object.entries(change.look).map(([name, value]) => `${name} = ${toml(value)}\n`).join("")}`),
    card(change, `style = "style.${nameOf(i)}"\n`),
  ].join("\n")).join("\n"),
};
