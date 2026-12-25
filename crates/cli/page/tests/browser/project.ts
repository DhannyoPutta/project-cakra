// A small project on the real board, started from the source of the program. It needs only
// SQL. Its texts try to be HTML, because a project can come from a stranger.
//
// BOARD can name one that is served already, for browsers on another system.

import { spawn } from "node:child_process";
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import process from "node:process";
import { nap } from "./browser.ts";

/** What must be shown as it is. As HTML, it would set `window.isHtml` and be an element. */
export const HOSTILE = `<img src="x" onerror="window.isHtml = 1"><from-project>bold</from-project>`;
export const ROWS = 450;

const FILES = {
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

export type Served = {
  address: string;
  /** Changes the step `numbered`, so that it has to run again and gives the same. */
  change: () => void;
  close: () => void;
};

export async function serveProject(): Promise<Served> {
  const { BOARD } = process.env;
  if (BOARD) return { address: BOARD, change: () => {}, close: () => {} };
  const root = join(import.meta.dirname, "../../../../..");
  const place = mkdtempSync(join(tmpdir(), "cakrawala-board-"));
  const folder = join(place, "small");
  mkdirSync(folder);
  for (const [name, text] of Object.entries(FILES)) writeFileSync(join(folder, name), text);

  const words = ["run", "-q", "-p", "cakrawala", "--", "board", "--no-open", folder];
  const env = { ...process.env, CAKRAWALA_HOME: join(place, "home") };
  const program = spawn("cargo", words, { cwd: root, env });
  let said = "";
  let isOver = false;
  program.stdout!.on("data", (part) => (said += String(part)));
  program.stderr!.on("data", (part) => (said += String(part)));
  program.on("error", (why) => (said += String(why)));
  program.on("exit", () => (isOver = true));
  let changes = 0;
  const change = () => {
    const text = `${FILES["numbered.sql"]}-- change ${(changes += 1)}\n`;
    writeFileSync(join(folder, "numbered.sql"), text);
  };
  const close = () => {
    program.kill();
    rmSync(place, { recursive: true, force: true, maxRetries: 5, retryDelay: 200 });
  };
  // The program may have to be built first.
  for (let tries = 0; tries < 6000 && !isOver; tries += 1) {
    const address = /http:\S+#key=\w+/.exec(said)?.[0];
    if (address) return { address, change, close };
    await nap(100);
  }
  close();
  throw new Error(`the board did not start: ${said}`);
}

/** Runs everything, and waits until it is over. */
export async function runAll(address: string): Promise<void> {
  const [start, key] = address.split("/#key=") as [string, string];
  const headers = { "Cakrawala-Key": key, "Content-Type": "application/json" };
  const began = await fetch(`${start}/api/run`, { method: "POST", headers, body: "{}" });
  if (!began.ok) throw new Error(await began.text());
  for (let tries = 0; tries < 300; tries += 1) {
    const { run, steps } = await (await fetch(`${start}/api/state`, { headers })).json();
    const total = steps.find(({ name }: { name: string }) => name === "total");
    if (run === null && total.standing.ran_at) return;
    await nap(100);
  }
  throw new Error("the run did not end");
}
