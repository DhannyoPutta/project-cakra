// node --test crashes.test.mjs
import assert from "node:assert"; import { spawnSync } from "node:child_process"; import test from "node:test";
import { Crashes } from "./crashes.mjs";
const of = (pages, ...lines) => { const all = new Crashes(); all.pages = pages; for (const line of lines) assert(all.hear(line)); return all; };

test("the crash reporter is counted and is no fault", () => {
  const all = of(2, "crashed crashpad-handler 80000003", "crashed crashpad-handler 80000003");
  assert.deepEqual([all.reporter, all.faults], [2, []]);
  assert.match(all.words(true).join("\n"), /crashed 2 times for 2 pages[^]*page and browser: no crash/);
});
test("the page, the browser, another end of the reporter and one that nobody watched are faults", () => {
  for (const line of ["crashed renderer c0000005", "crashed main 80000003", "crashed gpu-process 80000003", "crashed crashpad-handler c0000005", "unwatched 4711"]) {
    const all = of(1, "crashed crashpad-handler 80000003", line);
    assert.equal(all.faults.length, 1, line); assert.match(all.words(true).join("\n"), /FAILED/, line);
  }
});
test("a strict box without any crash of the reporter is told, because then the counter may be blind", () => {
  assert.match(of(3).words(true).join("\n"), /look before you believe/); assert.doesNotMatch(of(3).words(false).join("\n"), /look before/);
});
test("other lines are not about crashes", () => { for (const line of ["shown", "ended", "problem browser 3 80004005", "answer crashed x"]) assert(!new Crashes().hear(line)); });
test("a fault also fails the program, however it ends", () => {
  const run = (line) => spawnSync(process.execPath, ["--input-type=module", "-e", `import { Crashes } from "${new URL("crashes.mjs", import.meta.url)}"; const all = new Crashes(); all.hear("${line}"); process.on("exit", () => { if (all.faults.length) process.exitCode = 1; }); process.exit();`]).status;
  assert.deepEqual([run("crashed renderer c0000005"), run("crashed crashpad-handler 80000003")], [1, 0]);
});
