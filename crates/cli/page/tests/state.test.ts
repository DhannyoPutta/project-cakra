import assert from "node:assert/strict";
import { test } from "node:test";
import { hasRoom, sizeOf } from "../src/canvas/cards.ts";
import { kindOf } from "../src/panel/kinds.ts";
import { firstOf, runAllWords, titleOf, noResultYet, needsYes, openOf, runWords, withElsewhere, withRun, type Standing, type State } from "../src/state.ts";
import { cafe, cafeState } from "./cafe.ts";

const find = (state: State, name: string) =>
  cafe(state).cards.find((card) => card.name === name)!;

test("the title is the name of the project, or of its folder if that cannot be read", () => {
  const title = (name: string | null, folder: string) => titleOf({ ...cafeState(), name, folder });
  assert.equal(title("cafe", "/home/me/Work"), "cafe");
  assert.equal(title(null, "/home/me/Work"), "Work");
  assert.equal(title(null, "C:\\Users\\me\\Work\\"), "Work");
  assert.equal(title(null, "/"), "/");
});

test("the heaviest card has the sign that the terminal uses", () => {
  assert.deepEqual(find(cafeState(), "chart").grade, { word: "▲ Light", tone: "light" });
  assert.deepEqual(find(cafeState(), "forecast").grade, { word: "Light", tone: "light" });
  const nobody = { ...cafeState(), overall: { ...cafeState().overall!, heaviest: null } };
  assert.equal(find(nobody, "chart").grade!.word, "Light");
});

test("the café as cards", () => {
  const { cards, wires } = cafe();
  assert.deepEqual(cards.map(({ name }) => name), ["sales", "daily", "forecast", "chart", "shopping"]);
  assert.equal(wires.length, 6);
  const [sales, daily, forecast, chart, shopping] = cards;
  assert.equal(sales!.kind, "data/sales.csv");
  assert.equal(sales!.grade, null);
  assert.equal(sales!.foot.text, "126 rows");
  assert.deepEqual(daily!.grade, { word: "Light", tone: "light" });
  assert.deepEqual(daily!.foot, { mark: "✓", tone: "light", text: "42 rows" });
  assert.deepEqual(forecast!.results, [
    { name: "busiest", shape: "value" }, { name: "cups", shape: "table" },
  ]);
  // Several results: only the number of rows shows.
  assert.equal(forecast!.look, null);
  assert.deepEqual(chart!.inputs.map(({ shape }) => shape), ["table", "table", "value"]);
  assert.equal(chart!.foot.text, "picture");
  assert.deepEqual(shopping!.look, { value: "15.0", isOld: false });
});

test("each card says how heavy its step is, how it grows and how much work it is", () => {
  const state = cafeState();
  const labels = (name: string) => {
    const { grade, growth, work } = find(state, name);
    return [grade?.word, growth, work?.text, work?.isGuess];
  };
  assert.deepEqual(labels("daily"), ["Light", "O(n log n)", "58 MB", false]);
  assert.deepEqual(labels("sales"), [undefined, null, undefined, undefined]);
  const chart = state.steps!.find(({ name }) => name === "chart")!;
  chart.weight = { ...chart.weight!, by: "guess", work: "~228 MB" };
  assert.deepEqual(labels("chart"), ["▲ Light", "O(n)", "~228 MB", true]);
});

test("a card with a picture is as large before the first run", () => {
  const state = cafeState();
  const after = sizeOf(find(state, "chart"));
  const chart = state.steps!.find(({ name }) => name === "chart")!;
  chart.looks = [];
  assert.deepEqual(sizeOf(find(state, "chart")), after);
});

test("each way that a step can stand has words and never only a colour", () => {
  const ways: [Standing["is"], string, string][] = [
    ["asks_first", "", ""], ["would_run", "would run", "has not run yet"],
    ["may_run", "may run", "if a says yes"], ["failed", "failed", "after 2 s"],
    ["failed", "would run", "failed last time"],
    ["cannot_run", "cannot run", "no such file"], ["skipped", "skipped", "a said no"],
    ["stopped", "stopped", ""], ["not_run", "not run", "it would go over"],
    ["inside", "", "runs inside b"], ["waiting", "waiting", "a"], ["running", "running", ""],
  ];
  for (const [is, word, more] of ways) {
    const state = cafeState();
    const daily = state.steps!.find(({ name }) => name === "daily")!;
    daily.standing = { is, word, more };
    const { foot } = find(state, "daily");
    assert(foot.text.length > 3, is);
  }
});

test("what is not known says so, and an input with two sources is one point", () => {
  const state = cafeState();
  const chart = state.steps!.find(({ name }) => name === "chart")!;
  chart.weight = null;
  chart.inputs.push({ ...chart.inputs[0]!, from: "sales" });
  const card = find(state, "chart");
  assert.deepEqual(card.grade, { word: "Unknown", tone: "note" });
  assert.equal(card.inputs.length, 3);
});

test("a skipped step says so in one word, and the panel says why", () => {
  const state = cafeState();
  const daily = state.steps!.find(({ name }) => name === "daily")!;
  daily.standing = { is: "skipped", word: "skipped", more: "low_stock said yes" };
  assert.equal(find(state, "daily").foot.text, "skipped");
});

test("a step that failed earlier does not only say that it would run", () => {
  const state = cafeState();
  const daily = state.steps!.find(({ name }) => name === "daily")!;
  daily.standing = { is: "failed", word: "would run", more: "failed last time" };
  assert.equal(find(state, "daily").foot.text, "failed last time");
});

test("a new step has the same words before and after the first yes", () => {
  const state = cafeState();
  const daily = state.steps!.find(({ name }) => name === "daily")!;
  daily.standing = { is: "asks_first", word: "", more: "" };
  const before = find(state, "daily").foot;
  daily.standing = { is: "would_run", word: "would run", more: "has not run yet" };
  assert.deepEqual(find(state, "daily").foot, before);
  // So short that the amount of work has room next to it.
  assert(hasRoom(find(state, "daily")));
});

test("the board opens with what failed, or else with the heaviest", () => {
  const state = cafeState();
  assert.equal(firstOf(state), "chart");
  state.steps!.find(({ name }) => name === "forecast")!.standing.is = "failed";
  assert.equal(firstOf(state), "forecast");
  assert.equal(firstOf({ ...state, steps: [], overall: null }), null);
});

test("the button of a step says what it runs", () => {
  const state = cafeState();
  const stand = (name: string, is: Standing["is"]) => {
    state.steps!.find((step) => step.name === name)!.standing = { is, word: "", more: "" };
  };
  assert.equal(runWords(state, "chart"), null);
  assert.equal(runWords(state, "sales"), null);
  stand("chart", "would_run");
  assert.equal(runWords(state, "chart"), "Run chart");
  // `daily` comes before `forecast`, which is fine itself.
  stand("daily", "failed");
  assert.equal(runWords(state, "chart"), "Run chart and what it needs");
  assert.equal(runWords(state, "daily"), "Run daily");
});

test("the button at the top never says that all is well when it is not", () => {
  const state = cafeState();
  assert.deepEqual(runAllWords(state), { words: "Up to date", isOff: true });
  state.overall!.would_run = 1;
  assert.deepEqual(runAllWords(state), { words: "Run 1 step", isOff: false });
  state.overall!.would_run = 0;
  // Such as without the login of a database.
  state.steps![1]!.standing = { is: "cannot_run", word: "cannot run", more: "no login" };
  assert.deepEqual(runAllWords(state), { words: "Cannot run", isOff: true });
  state.run = { step: null, is_light: false, seconds: 1, is_stopping: false, has_started: true };
  assert.deepEqual(runAllWords(state), { words: "Running", isOff: true });
  // Nobody has to wait for what runs by itself.
  state.run.is_light = true;
  state.overall!.would_run = 2;
  assert.deepEqual(runAllWords(state), { words: "Run 2 steps", isOff: false });
});

test("progress changes only the steps that run", () => {
  const state = cafeState();
  const run = { step: null, is_light: false, seconds: 1, is_stopping: false, has_started: true };
  const progress = { part: 0.459, done: "1 GB", more: "of 2.2 GB" };
  const standing: Standing = { is: "running", word: "running", more: "", seconds: 1.5, progress };
  const next = withRun(state, { run, steps: { daily: standing } });
  assert.equal(next.run, run);
  assert.equal(next.steps![3], state.steps![3]);
  assert.deepEqual(find(next, "daily").foot, { mark: "", tone: "medium", text: "45%", seconds: 1.5 });
  delete standing.progress;
  standing.word = "getting Python packages";
  assert.equal(find(next, "daily").foot.text, "packages");
  standing.word = "running";
  assert.equal(find(next, "daily").foot.text, "running");
});

test("kinds of columns in plain words", () => {
  const word = (type: string) => kindOf(type).word;
  assert.deepEqual(
    ["HUGEINT", "INTEGER", "DOUBLE", "DECIMAL(18,3)", "VARCHAR", "TIMESTAMP WITH TIME ZONE",
      "INTEGER[]", "GEOMETRY"].map(word),
    ["whole number", "whole number", "number", "number", "text", "date and time", "list",
      "geometry"],
  );
});

test("an empty panel says that Python waits for a click", () => {
  assert.equal(noResultYet({ kind: "python" }), "No result yet. Python steps start only when you click Run.");
  assert.equal(noResultYet({ kind: "sql" }), "No result yet.");
});

test("a step that can be heavier than what is known of it is named", () => {
  const steps = cafeState().steps!;
  assert.equal(openOf(steps), null);
  const why = "Most of the time in its last run it did nothing, and its work does not show that.";
  const step = steps.find(({ name }) => name === "forecast")!;
  step.unknown = { why, place: null };
  assert.deepEqual(openOf(steps), { name: "forecast", why });
  // Nothing at all is known of this one, and that is said elsewhere.
  step.weight = null;
  assert.equal(openOf(steps), null);
});

test("while another program runs, only what can run now may be running", () => {
  const state = { ...cafeState(), is_running_elsewhere: true };
  const all = (is: Standing["is"], ...names: string[]) => {
    for (const step of state.steps!) {
      if (names.includes(step.name)) step.standing = { is, word: "would run", more: "has not run yet" };
    }
  };
  const running = () => withElsewhere(state).steps!.filter(({ standing }) => standing.is === "elsewhere").map(({ name }) => name);
  assert.deepEqual(running(), [], "everything is up to date");
  all("would_run", "daily", "forecast", "chart", "shopping");
  assert.deepEqual(running(), ["daily"]);
  all("up_to_date", "daily");
  assert.deepEqual(running(), ["forecast"]);
  // SQL inside another step never has a result that one could wait for.
  all("inside", "daily");
  assert.deepEqual(running(), ["forecast"]);
  // It tries again what failed before.
  all("failed", "forecast");
  assert.deepEqual(running(), ["forecast"]);
  // Of two that can give an input, one is enough if the other was left out.
  all("up_to_date", "forecast", "chart");
  state.wires!.push({ from: "chart", to: "shopping", input: "forecast", result: "output", answer: null });
  assert.deepEqual(running(), ["shopping"]);
  all("skipped", "chart");
  assert.deepEqual(running(), ["shopping"]);
  all("would_run", "chart");
  assert.deepEqual(running(), ["chart"]);
  assert.deepEqual(runAllWords(state), { words: "Running", isOff: true });
  assert.equal(withElsewhere({ ...state, is_running_elsewhere: false }).steps, state.steps);
});

test("light SQL that waits for a yes says so, if there is any", () => {
  const state = cafeState();
  assert.equal(needsYes(state), false);
  state.question = { id: "1", name: "cafe", folder: "/cafe", rows: [], rest: [] };
  assert.equal(needsYes(state), true);
  assert.equal(needsYes({ ...state, light: { ...state.light, is_on: false } }), false);
  assert.equal(needsYes({ ...state, steps: state.steps!.filter(({ kind }) => kind !== "sql") }), false);
});

test("a mistake in SQL is what one sees first", () => {
  const state = cafeState();
  const step = state.steps!.find(({ name }) => name === "shopping")!;
  step.mistake = { short: "no column called pric", message: "all of it" };
  const card = cafe(state).cards.find(({ name }) => name === "shopping")!;
  assert.deepEqual(card.grade, { word: "Mistake", tone: "extreme" });
  assert.deepEqual(card.foot, { mark: "", tone: "extreme", text: "no column called pric" });
  assert.equal(firstOf(state), "shopping");
});
