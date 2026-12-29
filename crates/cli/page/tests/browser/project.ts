// Small projects on the real board, started from the source of the program.
//
// BOARD_SMALL, BOARD_ASKING, BOARD_HEAVY, BOARD_PAGE, BOARD_EDIT, BOARD_BUILD, BOARD_KNOBS, BOARD_TRY,
// BOARD_VIEW, BOARD_PAST, BOARD_OFFER, BOARD_STORY, BOARD_TABLE, BOARD_CHARTS, BOARD_LOOKS and BOARD_PINS can name
// ones that are served already, for browsers on another system.

import { spawn } from "node:child_process";
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import process from "node:process";
import { usual, type Part } from "../../src/panel/areas.ts";
import type { Change } from "../../src/change.ts";
import type { State } from "../../src/state.ts";
import { nap } from "./browser.ts";
import { CHARTS, HOSTILE, IMAGES } from "./gallery.ts";
import { LOOKS } from "./looks.ts";

export { HOSTILE };
export const ROWS = 450;

type Files = Record<string, string>;

/** Needs only SQL. Its texts try to be HTML, because a project can come from a stranger. */
const SMALL: Files = {
  "cakrawala.toml": `[project]
name = "<b>small</b>"
format = 1

[nodes.sales]
data = "sales.csv"

[nodes.numbered]
code = "numbered.sql"
inputs = ["sales"]
save = true

[nodes.many]
code = "many.sql"
inputs = ["numbered"]
gives = "choice"

[nodes.total]
code = "total.sql"
inputs = ["numbered"]
after = ["many.yes"]

[nodes.nothing]
code = "nothing.sql"
inputs = ["numbered"]
after = ["many.no"]
`,
  "sales.csv": `day,cups\n${Array.from({ length: ROWS }, (_, i) => `${i + 1},${i % 7}\n`).join("")}`,
  "numbered.sql": `-- ${HOSTILE}
select day, cups, '${HOSTILE}' as "<i>text</i>" from sales order by day\n`,
  "many.sql": "select count(*) > 10 from numbered\n",
  "total.sql": "select sum(cups) as cups from numbered\n",
  "nothing.sql": "select 'nothing' as word from numbered limit 1\n",
};

/** Has programs, so it asks before its first run. They need bash. */
const ASKING: Files = {
  "cakrawala.toml": `[project]
name = "asking"
format = 1

[nodes.quick]
code = "quick.sql"

[nodes.slow]
run = ["bash", "slow.sh"]
gives = "txt"

[nodes.last]
run = ["bash", "last.sh", "{slow}"]
inputs = ["slow"]
gives = "txt"
`,
  "quick.sql": "select 1 as n\n",
  "slow.sh": "for i in 1 2 3 4 5 6 7 8; do echo $i/8 >&2; sleep 0.3; done\necho slow\n",
  "last.sh": "cat $1\n",
};

/** Has a step that would never end. */
const HEAVY: Files = {
  "cakrawala.toml": `[project]
name = "heavy"
format = 1

[nodes.daily]
code = "daily.sql"

[nodes.pairs]
code = "pairs.sql"
save = true

[nodes.report]
code = "report.sql"
inputs = ["pairs"]
`,
  "daily.sql": "select 1 as day\n",
  "pairs.sql":
    "select count(*) as n from range(10000000) a, range(10000000) b where hash(a, b) = 1\n",
  "report.sql": "select n + 1 as n from pairs\n",
};

/** Has a page as a result. It needs bash. */
const PAGE: Files = {
  "cakrawala.toml": `[project]
name = "page"
format = 1

[nodes.report]
run = ["bash", "report.sh"]
gives = "html"
`,
  "report.sh": "cat <<'END'\n<p>nothing</p>\nEND\n",
};

/** For changing code. The program needs nothing, because it never runs. */
const EDIT: Files = {
  "cakrawala.toml": `[project]
name = "edit"
format = 1

[nodes.first]
code = "nodes/first.sql"
save = true

[nodes.second]
code = "nodes/second.sql"
inputs = ["first"]

[nodes.told]
run = ["bash", "nodes/told.sh"]
gives = "txt"

[nodes.said]
run = ["echo", "hello"]
gives = "txt"
`,
  "nodes/first.sql": "SELECT 1 AS n\n",
  "nodes/second.sql": "SELECT n + 1 AS n FROM first\n",
  "nodes/told.sh": "echo told\n",
};

/** For new steps and wires. Nothing in it runs but SQL. */
const BUILD: Files = {
  "cakrawala.toml": `[project]
name = "build"
format = 1

[nodes.numbers]
data = "numbers.csv"

# Adds one.
[nodes.first]
code = "first.sql"
inputs = ["numbers"]

[nodes.second]
code = "second.sql"
inputs = ["first"]

[nodes.many]
code = "many.sql"
inputs = ["numbers"]
gives = "choice"

[nodes.told]
run = ["bash", "told.sh", "{days}"]
settings = { days = 7 }
gives = "txt"
`,
  "numbers.csv": "n\n1\n2\n",
  "more/Sales 2026.csv": "cups\n3\n",
  "first.sql": "SELECT n + 1 AS n FROM numbers\n",
  "second.sql": "SELECT n + 1 AS n FROM first\n",
  "many.sql": "SELECT count(*) > 10 FROM numbers\n",
  "told.sh": "echo $1\n",
};

/** A step for each way in which code says what it takes. Nothing in it runs. */
const KNOBS: Files = {
  "cakrawala.toml": `[project]
name = "knobs"
format = 1

[nodes.numbers]
data = "numbers.csv"

[nodes.forecast]
code = "forecast.py"
inputs = ["numbers"]

[nodes.last]
code = "last.sql"
inputs = ["forecast"]

[nodes.report]
run = ["python", "report.py", "{numbers}", "--days", "7"]
inputs = ["numbers"]
gives = "txt"

[nodes.many]
code = "many.py"
inputs = ["numbers"]
`,
  "numbers.csv": "n\n1\n2\n",
  "forecast.py": `from typing import Literal

def run(numbers, days: int = 7, average: Literal["mean", "median"] = "mean", round_to: float = 0.1, skip_holidays: bool = False, title: str = "${HOSTILE.replaceAll(`"`, "'")}", city: str | None = None):
    return numbers
`,
  "last.sql": "SELECT * FROM forecast\n",
  "report.py": `import argparse

parser = argparse.ArgumentParser()
parser.add_argument("numbers")
parser.add_argument("--days", type=int, default=5)
parser.add_argument("--quiet", action="store_true")
print(parser.parse_args().days)
`,
  "many.py": `from typing import Literal\n\ndef run(numbers, city: Literal[${Array.from({ length: 60 }, (_, i) => `"city ${i + 1}"`).join(", ")}] = "city 1", ${Array.from({ length: 13 }, (_, i) => `n${i + 1}: int = ${i + 1}`).join(", ")}):\n    return numbers\n`,
  "pyproject.toml": '[project]\nname = "p"\nversion = "0"\nrequires-python = ">=3.10"\n',
  "uv.lock": 'version = 1\nrevision = 3\nrequires-python = ">=3.10"\n\n[[package]]\nname = "p"\nversion = "0"\nsource = { virtual = "." }\n',
};

/** For the scratchpad. Python needs uv, but no packages. */
const TRY: Files = {
  "cakrawala.toml": `[project]
name = "try"
format = 1

[nodes.sales]
data = "sales.csv"

[nodes.daily]
code = "daily.sql"
inputs = ["sales"]
save = true
`,
  "sales.csv": `day,cups\n${Array.from({ length: 30 }, (_, i) => `${i + 1},${i % 7}\n`).join("")}`,
  "daily.sql": `SELECT day, cups, '${HOSTILE}' AS note FROM sales ORDER BY day\n`,
  "pyproject.toml": '[project]\nname = "p"\nversion = "0"\nrequires-python = ">=3.10"\n',
  "uv.lock": 'version = 1\nrevision = 3\nrequires-python = ">=3.10"\n\n[[package]]\nname = "p"\nversion = "0"\nsource = { virtual = "." }\n',
};

/** Has a view with every kind of card. Its texts try to be HTML too. */
const VIEW: Files = {
  "cakrawala.toml": `[project]
name = "view"
format = 1

[nodes.sales]
data = "sales.csv"

[nodes.daily]
code = "daily.sql"
inputs = ["sales"]
save = true

[nodes.total]
code = "total.sql"
inputs = ["daily"]

[nodes.part]
code = "part.sql"
inputs = ["daily"]

[nodes.copy]
code = "part.sql"
inputs = { daily = "part" }
`,
  "part.sql": "SELECT day, cups FROM daily\n",
  "sales.csv": `day,cups\n${Array.from({ length: 28 }, (_, i) => `2026-11-${String(i + 1).padStart(2, "0")},${i + 1}\n`).join("")}`,
  "daily.sql": `SELECT day, cups, cups - 1 AS low, cups + 1 AS high, '${HOSTILE}' AS note FROM sales ORDER BY day\n`,
  "total.sql": "SELECT sum(cups)::INTEGER AS cups FROM daily\n",
  "views/week.toml": `# Who changes this file on the board leaves this line alone.
title = '${HOSTILE}'

[[card]]
title = "Sold"
value = "total"
note = '${HOSTILE}'
across = "day"
draw = [
  { band = ["low", "high"], from = "daily", name = "Likely" },
  { line = "cups", from = "daily", name = '${HOSTILE}' },
]
text = '${HOSTILE}'

[[card]]
title = "Days"
table = "daily"
rows = 3

[[card]]
title = "Wrong name"
value = "totl"

[[card]]
title = "Wrong column"
across = "day"
draw = [
  { bars = "cupps", from = "daily" },
]
`,
};

/** For earlier runs. What it is and what it gives try to be HTML too. */
const PAST: Files = {
  "cakrawala.toml": `[project]
name = "past"
format = 1

[nodes.sales]
data = "sales.csv"

[nodes.daily]
code = "daily.sql"
inputs = ["sales"]
save = true

[nodes.total]
code = "total.sql"
inputs = ["daily"]

[nodes.drawn]
run = ["bash", "drawn.sh", "{total}"]
inputs = ["total"]
gives = "svg"
`,
  "drawn.sh": `echo "<svg xmlns='http://www.w3.org/2000/svg'><text y='20'>$(cksum < "$1")</text></svg>"\n`,
  "sales.csv": "day,cups\n1,3\n2,4\n3,5\n",
  "daily.sql": `SELECT day, cups, '${HOSTILE}' AS note FROM sales ORDER BY day\n`,
  "total.sql": "SELECT sum(cups)::INTEGER AS cups FROM daily\n",
  "views/cups.toml": `[[card]]\ntitle = "Ready-made"\nshow = { part = "scatter_plot", from = "daily", across = "day", of = "cups" }\n`,
};

/** Has a story that tries to be HTML, to run something and to load something. */
const STORY: Files = {
  "cakrawala.toml": `[project]
name = "story"
format = 1

[nodes.sales]
data = "sales.csv"

[nodes.daily]
code = "daily.sql"
inputs = ["sales"]
save = true

[nodes.total]
code = "total.sql"
inputs = ["daily"]
`,
  "sales.csv": `day,cups\n${Array.from({ length: 28 }, (_, i) => `2026-11-${String(i + 1).padStart(2, "0")},${i + 1}\n`).join("")}`,
  "daily.sql": "SELECT day, cups FROM sales ORDER BY day\n",
  "total.sql": "SELECT sum(cups)::INTEGER AS cups FROM daily\n",
  "stories/daily.md": `# Cups ${HOSTILE}

We sold **{total}** cups, see [the page](https://example.org/cups) and [this](javascript:window.isHtml=1).

${HOSTILE}

![far away](https://example.org/one.png) ![out](../daily.sql)

$$\\frac{a}{b}$$

\`\`\`card
title = '${HOSTILE}'
across = "day"
draw = [
  { line = "cups", from = "daily", name = "Cups" },
]
\`\`\`

The end.
`,
};

type Offer = { name: string; why: string; runs: boolean; again?: boolean; files: (now: Files) => Files };

/** What an agent proposes in `OFFER`. What it says tries to be HTML. */
const OFFERS: Offer[] = [
  {
    name: "robust",
    why: `The median is calmer. ${HOSTILE}`,
    runs: true,
    files: (): Files => ({
      "total.sql": "SELECT median(cups)::INTEGER AS cups FROM daily\n",
      "best.sql": `SELECT min(day) AS day, '${HOSTILE}' AS note FROM daily\n`,
    }),
  },
  {
    name: "louder",
    why: "It says more.",
    // It has a new program, which only the user can allow.
    runs: false,
    files: (now: Files): Files => ({
      "cakrawala.toml": `${now["cakrawala.toml"]}\n[nodes.said]\nrun = ["echo", "hello"]\ngives = "value"\n`,
      "views/week.toml": `${now["views/week.toml"]!.replace("All cups", "Cups on average")}
[[card]]
title = ${JSON.stringify(`Each day ${HOSTILE}`)}
across = "day"
draw = [{ line = "cups", from = "daily" }]

[[card]]
title = "Ready-made"
show = { part = "bar_chart", from = "daily", across = "day", of = "cups" }
[card.style]
names = { cups = ${JSON.stringify(HOSTILE)} }
`,
      "views/words.toml": `[[card]]\ntitle = "What it says"\nvalue = "said"\n`,
      "stories/total.md": `The average of all days. ${HOSTILE}\n`,
    }),
  },
];

/** The same agent changes its mind. */
export const OTHER_OFFER: Offer = {
  name: "robust",
  why: "The median is calmer. I also left out the empty days.",
  runs: true,
  again: true,
  files: () => ({ "best.sql": `SELECT min(day) AS day, '${HOSTILE}' AS note FROM daily WHERE cups > 0\n` }),
};

/** Something for an agent to change. */
const OFFER: Files = {
  "cakrawala.toml": `[project]
name = "offer"
format = 1

[nodes.sales]
data = "sales.csv"

[nodes.daily]
code = "daily.sql"
inputs = ["sales"]
save = true

[nodes.total]
code = "total.sql"
inputs = ["daily"]

[nodes.best]
code = "best.sql"
inputs = ["daily"]
`,
  "sales.csv": "day,cups\n1,3\n2,4\n3,20\n",
  "daily.sql": "SELECT day, cups FROM sales ORDER BY day\n",
  "total.sql": "SELECT avg(cups)::INTEGER AS cups FROM daily\n",
  "best.sql": `SELECT max(day) AS day, '${HOSTILE}' AS note FROM daily\n`,
  "views/week.toml": `title = "Week"\n\n[[card]]\ntitle = "Cups"\nvalue = "total"\nnote = "All cups"\n`,
  "stories/total.md": "All days together.\n",
};

/** Tables to sort and filter. One is so large that this is no light work. */
const TABLE: Files = {
  "cakrawala.toml": `[project]
name = "table"
format = 1

[nodes.visits]
data = "visits.csv"

[nodes.few]
code = "few.sql"
inputs = ["visits"]
save = true

[nodes.large]
code = "large.sql"
save = true
`,
  "visits.csv": `id,day,shop,visitors,note\n${Array.from({ length: 600 }, (_, i) =>
    `${10001 + i},2026-0${1 + (i % 6)}-${10 + (i % 18)},${["Harbour", '"Old Town"', "airport", ""][i % 4]},${((i * 7919) % 600) * 10_000},text ${i}\n`).join("")}`,
  "few.sql": `SELECT 1 AS n, '${HOSTILE}' AS "${HOSTILE.replaceAll('"', '""')}" UNION ALL SELECT 2, 'other'\n`,
  "large.sql": "SELECT 1 AS a, 'x' AS b, range AS c FROM range(40000000)\n",
};

/** Its results are drawn on the canvas. */
const PINS: Files = {
  "cakrawala.toml": `[project]
name = "pins"
format = 1

[nodes.sales]
data = "sales.csv"

[nodes.daily]
code = "daily.sql"
inputs = ["sales"]
save = true

[nodes.good]
code = "good.sql"
inputs = ["daily"]
gives = "choice"

[nodes.never]
code = "never.sql"
inputs = ["daily"]
after = ["good.no"]

[nodes.weekly]
code = "weekly.sql"
inputs = ["daily"]
`,
  "sales.csv": `day,cups\n${Array.from({ length: 28 }, (_, i) => `2026-11-${String(i + 1).padStart(2, "0")},${i + 1}\n`).join("")}`,
  "daily.sql": "SELECT day, cups, strftime(day, '%d') AS name FROM sales ORDER BY day\n",
  "good.sql": "SELECT count(*) > 7 FROM daily\n",
  "never.sql": "SELECT * FROM daily\n",
  "weekly.sql": "SELECT week(day) AS week, sum(cups) AS cups FROM daily GROUP BY 1\n",
};

const PROJECTS = { SMALL, ASKING, HEAVY, PAGE, EDIT, BUILD, KNOBS, TRY, VIEW, PAST, OFFER, STORY, TABLE, CHARTS, LOOKS, PINS };

export type Served = {
  address: string;
  /** Where the project is. Nothing for one that is served elsewhere. */
  folder: string | null;
  /** Changes a file of the project. Not possible for one that is served elsewhere. */
  change: ((file: string, how: (text: string) => string) => void) | null;
  /** Starts `cakrawala run`, as in a terminal. Gives what stops it. */
  runInTerminal: (() => () => void) | null;
  /** Opens another project from a second terminal, for the same user. Gives its folder. */
  openAlso: ((name: string, files: Files) => Promise<string>) | null;
  /** Proposes `OFFERS` or others, as an agent does it. */
  propose: ((offers?: Offer[]) => Promise<void>) | null;
  close: () => void;
};

let agent: Promise<string> | null = null;

/** Nothing on a command line can open a wallet for an agent, so a test of the program plays
 * one. Gives where it is. It is built only once, because that puts another program in the
 * place of the one that a board runs from. */
const buildAgent = (root: string) => (agent ??= (async () => {
  const words = ["test", "-p", "cakrawala", "--test", "board_proposals", "--no-run"];
  const build = spawn("cargo", words, { cwd: root, env: process.env });
  let said = "";
  build.stdout!.on("data", (part) => (said += String(part)));
  build.stderr!.on("data", (part) => (said += String(part)));
  await new Promise((done) => build.on("exit", done));
  const found = /Executable .*\((.+)\)/.exec(said)?.[1];
  if (!found) throw new Error(`the agent was not built: ${said}`);
  return found;
})());

/** `runsLight` is whether light SQL runs by itself, as it does for a new user. BOARD_TERMINAL
 * can name a board with a terminal that is served already. */
export async function serveProject(
  name: keyof typeof PROJECTS,
  runsLight = false,
  hasTerminal = false,
): Promise<Served> {
  const served = process.env[hasTerminal ? "BOARD_TERMINAL" : `BOARD_${name}`];
  if (served) return { address: served, folder: null, change: null, runInTerminal: null, openAlso: null, propose: null, close: () => {} };
  const files = { ...PROJECTS[name] };
  const root = join(import.meta.dirname, "../../../../..");
  const place = mkdtempSync(join(tmpdir(), "cakrawala-board-"));
  const folder = join(place, name.toLowerCase());
  mkdirSync(folder);
  for (const [file, content] of Object.entries({ ...files, ...(name === "CHARTS" && IMAGES) })) {
    mkdirSync(dirname(join(folder, file)), { recursive: true });
    writeFileSync(join(folder, file), content);
  }
  const manifest = join(folder, "cakrawala.toml");
  // Nothing can run until the switch is off.
  if (!runsLight) writeFileSync(manifest, "[project");

  if (name === "OFFER") await buildAgent(root);
  const words = ["run", "-q", "-p", "cakrawala", "--", "board", "--no-open", folder];
  const env: Record<string, string | undefined> = { ...process.env, CAKRAWALA_HOME: join(place, "home") };
  // An agent can run these tests too, and it cannot answer for the user.
  delete env["CLAUDE_CODE_CHILD_SESSION"];
  // A shell without settings of whoever runs the tests.
  if (hasTerminal) env["SHELL"] = "/bin/sh";
  const extra = hasTerminal ? ["--terminal"] : [];
  const program = spawn("cargo", [...words, ...extra], { cwd: root, env });
  let said = "";
  let isOver = false;
  program.stdout!.on("data", (part) => (said += String(part)));
  program.stderr!.on("data", (part) => (said += String(part)));
  program.on("error", (why) => (said += String(why)));
  program.on("exit", () => (isOver = true));
  const change = (file: string, how: (text: string) => string) => {
    files[file] = how(files[file] ?? "");
    mkdirSync(dirname(join(folder, file)), { recursive: true });
    writeFileSync(join(folder, file), files[file]);
  };
  const runInTerminal = () => {
    const words = ["run", "-q", "-p", "cakrawala", "--", "run", folder];
    // Alone in its group, because cargo does not pass on that it has to stop.
    const run = spawn("cargo", words, { cwd: root, env, detached: true });
    return () => void process.kill(-run.pid!, "SIGINT");
  };
  const openAlso = async (name: string, files: Files) => {
    const folder = join(place, name);
    mkdirSync(folder);
    for (const [file, text] of Object.entries(files)) writeFileSync(join(folder, file), text);
    const second = spawn("cargo", [...words.slice(0, -1), folder], { cwd: root, env });
    const code = await new Promise((done) => second.on("exit", done));
    if (code !== 0) throw new Error(`${name} did not open`);
    return folder;
  };
  const propose = async (all = OFFERS) => {
    const offers = all.map((offer) => ({ ...offer, files: offer.files(files) }));
    const OFFER = JSON.stringify({ folder, home: env["CAKRAWALA_HOME"], offers });
    // Cargo tells what it starts where DuckDB is, and starts this instead of the program.
    const runner = JSON.stringify([await buildAgent(root), "agent_of_the_page", "--exact", "--ignored"]);
    const words = ["run", "-q", "-p", "cakrawala", "--config", `target."cfg(all())".runner = ${runner}`];
    const agent = spawn("cargo", words, { cwd: root, env: { ...env, OFFER } });
    let said = "";
    agent.stdout!.on("data", (part) => (said += String(part)));
    agent.stderr!.on("data", (part) => (said += String(part)));
    if (await new Promise((done) => agent.on("exit", done)) !== 0) throw new Error(`nothing was proposed: ${said}`);
  };
  const close = () => {
    program.kill();
    rmSync(place, { recursive: true, force: true, maxRetries: 5, retryDelay: 200 });
  };
  // The program may have to be built first.
  for (let tries = 0; tries < 6000 && !isOver; tries += 1) {
    const address = /http:\S+#key=\w+/.exec(said)?.[0];
    if (address) {
      if (!runsLight) {
        await turnLight(address, false);
        writeFileSync(manifest, files["cakrawala.toml"]!);
        await untilState(address, ({ mistakes }) => mistakes === null);
      }
      return { address, folder, change, runInTerminal, openAlso, propose, close };
    }
    await nap(100);
  }
  close();
  throw new Error(`the board did not start: ${said}`);
}

function asker(address: string) {
  const [start, key] = address.split("/#key=") as [string, string];
  const headers = { "Cakrawala-Key": key, "Content-Type": "application/json" };
  return async (path: string, body?: object) => {
    const options = body ? { method: "POST", body: JSON.stringify(body) } : {};
    const answer = await fetch(`${start}${path}`, { ...options, headers });
    if (!answer.ok) throw new Error(await answer.text());
    return answer.json();
  };
}

export const turnLight = (address: string, on: boolean) => asker(address)("/api/at/1/light", { on });

/** What is in the file with the code of a step. */
export const codeOf = async (address: string, step: string): Promise<string> =>
  (await asker(address)(`/api/at/1/steps/${step}/code`)).text;

/** The story of a step. */
export const storyOf = async (address: string, step: string): Promise<string> =>
  (await asker(address)(`/api/at/1/steps/${step}/story`)).text;

/** What the board says about the project now. */
export const stateOf = (address: string): Promise<State> => asker(address)("/api/at/1/state");

/** Changes it like another editor. */
export const writeStory = (address: string, step: string, text: string) => write(address, `${step}/story`, text);

/** What the project file says about a step. */
export const linesOf = async (address: string, step: string): Promise<string> =>
  (await asker(address)(`/api/at/1/steps/${step}/section`)).text;

/** Changes it like another editor. */
export const writeCode = (address: string, step: string, text: string) => write(address, `${step}/code`, text);

async function write(address: string, what: string, text: string): Promise<void> {
  const path = `/api/at/1/steps/${what}`;
  const ask = asker(address);
  // The page can still be saving.
  while ((await ask(path, { text, before: (await ask(path)).version })).version === null);
}

/** Changes the project file, as the board does it. */
export const changeSteps = (address: string, change: Change) => asker(address)("/api/at/1/change", { change, place: null });

/** The areas as they are at first. They are kept for the user, so a test before can have moved
 * them. */
export const putBack = (address: string) => arrange(address, usual());

export const arrange = (address: string, areas: Part) => asker(address)("/api/areas", { is_hidden: false, areas });

async function untilState(address: string, isSo: (state: any) => boolean): Promise<void> {
  const ask = asker(address);
  for (let tries = 0; !isSo(await ask("/api/at/1/state")); tries += 1) {
    if (tries > 300) throw new Error("the project was never like that");
    await nap(100);
  }
}

/** Says yes to what the project asks. */
export async function allow(address: string): Promise<void> {
  const ask = asker(address);
  await untilState(address, ({ question }) => question !== null);
  await ask("/api/at/1/allow", { id: (await ask("/api/at/1/state")).question.id });
}

/** Says yes to what the project asks, runs everything, and waits until it is over. */
export async function allowAndRun(address: string): Promise<void> {
  await allow(address);
  await runEach(address);
}

/** Runs every step that has something to do. */
export async function runEach(address: string): Promise<void> {
  const ask = asker(address);
  if ((await ask("/api/at/1/state")).overall?.would_run !== 0) await ask("/api/at/1/run", {});
  await untilState(address, ({ run, steps }) =>
    run === null && steps.every(({ standing }: any) => standing.ran_at || standing.is === "data"));
}

/** Waits until all of `OFFERS` are on the board. */
export async function offered({ address, propose }: Served): Promise<void> {
  await propose?.();
  await untilState(address, ({ proposals }) => proposals.all.length === OFFERS.length);
}

/** Runs everything, and waits until it is over. */
export async function runAll(address: string): Promise<void> {
  await asker(address)("/api/at/1/run", {});
  await untilState(address, ({ run, steps }) => {
    const total = steps.find(({ name }: { name: string }) => name === "total");
    return run === null && total.standing.ran_at;
  });
}
