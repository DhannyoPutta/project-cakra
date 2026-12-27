import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { test } from "node:test";
import { beginning, draw, webAddress } from "../src/story/draw.ts";
import { read, type Piece, type Range } from "../src/story/read.ts";
import * as write from "../src/story/write.ts";
import type { Edit } from "../src/story/write.ts";

/** Each piece with its letters. */
const seen = (text: string) => read(text).map((piece) => `${piece.is}: ${text.slice(piece.from, piece.to)}`);
const only = <Is extends Piece["is"]>(text: string, is: Is) =>
  read(text).filter((piece): piece is Extract<Piece, { is: Is }> => piece.is === is);

test("the engine finds the same values", () => {
  const file = join(import.meta.dirname, "../../../engine/tests/stories.json");
  const cases: { text: string; renamed: string }[] = JSON.parse(readFileSync(file, "utf8"));
  assert(cases.length > 10);
  for (const { text, renamed } of cases) {
    let now = text;
    for (const { from, name } of only(text, "value").toReversed()) {
      if (name.split(".")[0] !== "forecast") continue;
      now = `${now.slice(0, from + 1)}plan${now.slice(from + 1 + "forecast".length)}`;
    }
    assert.equal(now, renamed);
  }
});

test("the example that was agreed on", () => {
  const text = [
    "# Why the average of the weekday", "",
    "Saturdays and Sundays sell far more.", "So every coming day gets **the same weekday** so far:", "",
    "$$f_d = \\frac{1}{n} \\sum_{i=1}^{n} c_{d-7i}$$", "",
    "The busiest day will be {forecast.busiest}.", "",
    "```card", 'across = "date"', "draw = [", '  { line = "cups", from = "daily" },', "]", "```",
  ].join("\n");
  const pieces = read(text);
  assert.deepEqual(pieces.map(({ is }) => is), ["heading", "bold", "equation", "value", "card"]);
  const [equation] = only(text, "equation");
  assert.deepEqual([equation!.text, equation!.isBlock], ["f_d = \\frac{1}{n} \\sum_{i=1}^{n} c_{d-7i}", true]);
  assert.equal(only(text, "card")[0]!.text, 'across = "date"\ndraw = [\n  { line = "cups", from = "daily" },\n]\n');
});

test("lines say what they are", () => {
  assert.deepEqual(seen("## A *b*\n#no\n> q\n- one\n  12) two\n---\n-no"), [
    "heading: ## A *b*", "italic: *b*", "quote: > q", "item: - one", "item:   12) two", "rule: ---",
  ]);
  const [one, two] = only("- one\n  12) two", "item");
  assert.deepEqual([one!.number, two!.number, two!.mark], [null, "12)", { from: 8, to: 11 }]);
});

test("bold and slanted words can be in each other", () => {
  assert.deepEqual(seen("***a***"), ["bold: ***a***", "italic: *a*"]);
  assert.deepEqual(seen("**a *b* c**"), ["bold: **a *b* c**", "italic: *b*"]);
  assert.deepEqual(seen("*a **b***"), ["italic: *a **b***", "bold: **b**"]);
  for (const text of ["a_long_name", "2 * 3 * 4", "**", "** a **", "*a", "a* b*", "* a", "\\*a\\*"]) {
    assert.deepEqual(read(text).filter(({ is }) => is === "bold" || is === "italic"), [], text);
  }
  assert.deepEqual(seen("_a_ __b__"), ["italic: _a_", "bold: __b__"]);
});

test("addresses are links, and pictures say where they are", () => {
  const [one, two] = only("[the *docs*](https://a.example/x) and https://b.example/y.", "link");
  assert.deepEqual([one!.address, two!.address], ["https://a.example/x", "https://b.example/y"]);
  assert.deepEqual(seen("[a](b"), []);
  assert.deepEqual(only("![A cup](pictures/a.png)", "picture"), [
    { is: "picture", from: 0, to: 24, words: "A cup", address: "pictures/a.png" },
  ]);
});

test("money is no equation, and what has no end stays a text", () => {
  assert.deepEqual(only("$5 and $6", "equation"), []);
  assert.deepEqual(only("$x$, $ x$, $a\\$", "equation").map(({ text }) => text), ["x"]);
  assert.deepEqual(read("```card\nvalue = 1").map(({ is }) => is), ["code block"]);
  assert.deepEqual(read("$$\nx").map(({ is }) => is), ["code block"]);
  const [empty] = only("```card\n```", "card");
  assert.deepEqual([empty!.text, empty!.inner], ["", { from: 8, to: 8 }]);
});

test("a long story is read in a moment", () => {
  const line = "The *busiest* day of **{forecast.busiest}** has $x_1$ [cups](https://a.example) `a` \\* _ * ** [\n";
  const text = line.repeat(2_600);
  const start = performance.now();
  assert(read(text).length > 10_000);
  // Nor does a strange one from somebody else keep the page busy.
  const odd = ["$a ", "`a ``b ", "a](b ", "[a ", "*a ", "```card\n```\n", "$$\n$$\n", "{a ", "a_ *b "];
  for (const one of odd) read(one.repeat(200_000 / one.length));
  read("*a ".repeat(30_000) + "b_ ".repeat(30_000));
  const size = 250_000;
  for (const one of [
    `[a](${" ".repeat(size)}`, `https://a${".".repeat(size)}a`, "$$a$$".repeat(size / 5) + "b", "\\!".repeat(size / 2),
    `${"-".repeat(size / 2)}${" ".repeat(size / 2)}a`,
  ]) read(one);
  assert(performance.now() - start < 4_000, `${performance.now() - start}`);
});

const known = (name: string) => name.startsWith("forecast");
const drawn = (text: string, chosen: Range | null = null) => draw(read(text), chosen, known);
/** What one sees, with `<...>` for what the page puts in. */
const shown = (text: string, chosen: Range | null = null) => {
  let [out, at] = ["", 0];
  const cuts = drawn(text, chosen).marks.filter((mark) => mark.is === "hidden" || mark.is === "inset" || mark.is === "sign");
  for (const mark of cuts.sort((a, b) => a.from - b.from || a.to - b.to)) {
    out += text.slice(at, mark.from) + (mark.is === "inset" ? `<${mark.key}>` : mark.is === "sign" ? mark.sign : "");
    at = mark.to;
  }
  return out + text.slice(at);
};
const at = (from: number, to = from): Range => ({ from, to });

test("marks are hidden until one works at them", () => {
  const text = "# Title\n- **a** {forecast.cups} [b](https://c.example) \\*";
  assert.equal(shown(text), "Title\n• a <value 1> b *");
  assert.equal(shown(text, at(3)), "# Title\n• a <value 1> b *");
  assert.equal(shown(text, at(12)), "Title\n• **a** <value 1> b *");
  assert.equal(shown(text, at(20)), "Title\n• a {forecast.cups} b *");
  assert.equal(shown(text, at(0, text.length)), text);
});

test("a chart that one writes shows below its text", () => {
  const text = "a\n```card\nvalue = 1\n```\nb";
  assert.equal(shown(text), "a\n<card 1>\nb");
  assert.equal(shown(text, at(12)), "a\n```card\nvalue = 1\n```<card 1>\nb");
  assert.equal(shown(text, at(0)), "a\n<card 1>\nb");
  assert.deepEqual([...drawn(text).insets.keys()], ["card 1"]);
});

test("braces are only values if there is such a step", () => {
  assert.equal(shown("{x} {forecast} {x.y}"), "{x} <value 1> <value 2>");
});

test("more than a story needs stays a text", () => {
  const { insets, marks } = drawn("![](a.png)\n".repeat(150) + "```card\n```\n".repeat(150));
  assert.equal(insets.size, 200);
  assert.equal(marks.filter((mark) => mark.is === "inset").length, 200);
});

test("a link says where it really goes", () => {
  const about = (address: string) => drawn(`[a](${address})`).marks.flatMap((mark) => ("about" in mark && mark.about ? [mark.about] : []))[0]!;
  assert.equal(about("https://a.example/x"), "Ctrl-click opens https://a.example/x");
  // A sign that turns the letters around, and a letter that only looks like an `a`.
  assert.equal(about("https://a.example/\u202egpj"), "Ctrl-click opens https://a.example/%E2%80%AEgpj");
  assert.match(about("https://\u0430pple.example"), /opens https:\/\/xn--/);
  assert.equal(webAddress("https://["), null);
});

test("only web pages and letters can be opened", () => {
  for (const address of ["https://a.example", "http://a.example/x?y", "mailto:a@b.example"]) assert(webAddress(address), address);
  for (const address of ["javascript:alert(1)", "file:///etc/passwd", "//a.example", "data:text/html,x", "x", "", " https://a"]) {
    assert.equal(webAddress(address), null, address);
    const looks = drawn(`[a](${address.trim()})`).marks.flatMap((mark) => ("look" in mark ? [mark.look] : []));
    if (address.trim() === address) assert(!looks.includes("link"), address);
  }
});

test("the board shows how a story begins, in plain words", () => {
  const begin = (text: string) => beginning(text, read(text), (name) => (name === "forecast.busiest" ? "Saturday" : null));
  assert.equal(begin("# Why *this*\n\nThe **busiest** day\nwill be {forecast.busiest}.\n```card\nx = 1\n```"), "Why this. The busiest day will be Saturday.");
  assert.equal(begin("- [one](https://a.example)\n- $x_1$ {gone.x}\n\n$$y$$"), "• one • x_1 {gone.x}");
  const long = begin("word ".repeat(100));
  assert(long.length <= 160 && long.endsWith("word…"), long);
  assert.equal(begin(" \n"), "");
});

/** Applies a change, with `|` around what is chosen before and after. */
function doing(how: (text: string, chosen: Range) => Edit | null, marked: string): string | null {
  const [from, last] = [marked.indexOf("|"), marked.lastIndexOf("|")];
  const text = marked.replaceAll("|", "");
  const edit = how(text, at(from, last === from ? from : last - 1));
  if (!edit) return null;
  const now = text.slice(0, edit.from) + edit.insert + text.slice(edit.to);
  const { chosen } = edit;
  const end = chosen.from === chosen.to ? "" : "|";
  return `${now.slice(0, chosen.from)}|${now.slice(chosen.from, chosen.to)}${end}${now.slice(chosen.to)}`;
}

test("bold and slanted, on and off again", () => {
  const cases: [typeof write.bold, string, string][] = [
    [write.bold, "a |b c| d", "a **|b c|** d"],
    [write.bold, "a **|b c|** d", "a |b c| d"],
    [write.bold, "a |b |c", "a **|b|** c"],
    [write.bold, "one tw|o", "one **tw|o**"],
    [write.bold, "one **tw|o**", "one tw|o"],
    [write.bold, "one | two", "one **|** two"],
    [write.italic, "|b|", "*|b|*"],
    [write.italic, "**|b|**", "***|b|***"],
    [write.italic, "***|b|***", "**|b|**"],
    [write.bold, "***|b|***", "*|b|*"],
    [write.bold, "*|b|*", "***|b|***"],
  ];
  for (const [how, before, after] of cases) assert.equal(doing(how, before), after, before);
});

test("headings and lists change whole lines", () => {
  const again = (how: typeof write.heading, text: string, times: number) =>
    Array.from({ length: times }).reduce<string>((text) => doing(how, text)!, text);
  assert.deepEqual([1, 2, 3, 4].map((times) => again(write.heading, "a\nti|tle\nb", times)), [
    "a\n# ti|tle\nb", "a\n## ti|tle\nb", "a\n### ti|tle\nb", "a\nti|tle\nb",
  ]);
  assert.equal(doing(write.list, "|a\n\nb|"), "- |a\n\n- b|");
  assert.equal(doing(write.list, "- |a\n\n- b|"), "|a\n\nb|");
  assert.equal(doing(write.list, "|"), "- |");
});

test("buttons work in an empty first line, and in a very long text", () => {
  assert.equal(doing(write.heading, "|\ntext"), "# |\ntext");
  assert.equal(doing(write.list, "|\ntext"), "- |\ntext");
  assert.equal(doing(write.card("value = 1"), "|\ntext"), "```card\nvalue = 1\n```\n\n|text");
  const start = performance.now();
  for (const text of [`${"*".repeat(250_000)}a`, `${"a".repeat(250_000)} b`, `${"\n".repeat(250_000)}a`]) {
    const end = { from: text.length, to: text.length };
    write.bold(text, end);
    write.picture("a.png")(text, end);
  }
  assert(performance.now() - start < 1_000, `${performance.now() - start}`);
});

test("links and equations choose what is missing", () => {
  assert.equal(doing(write.link, "see |docs| now"), "see [docs](|https://|) now");
  assert.equal(doing(write.link, "|https://a.example|"), "[|](https://a.example)");
  assert.equal(doing(write.equation, "a |x| b"), "a $|x|$ b");
  assert.equal(doing(write.equation, "a\n|\nb"), "a\n$$|$$\nb");
  assert.equal(doing(write.value("forecast.cups"), "a |"), "a {forecast.cups}|");
});

test("a chart gets lines of its own", () => {
  const card = "```card\nvalue = 1\n```";
  assert.equal(doing(write.card("value = 1\n"), "|"), `${card}\n\n|`);
  assert.equal(doing(write.card("value = 1"), "a|b\nc"), `ab\n\n${card}\n\n|c`);
  assert.equal(doing(write.card("value = 1"), "a\n\n|\n\nb"), `a\n\n${card}\n\n|b`);
  const text = `a\n\n${card}\n\nb`;
  const place = { from: 3, to: 3 + card.length };
  const change = write.changeCard(place, "value = 2");
  assert.equal(text.slice(0, change.from) + change.insert + text.slice(change.to), text.replace("1", "2"));
  // What is on a card can have such marks too.
  const other = 'text = """\n```sql\nSELECT 1\n```\n"""\n';
  assert.equal(only(doing(write.card(other), "|")!, "card")[0]!.text, other);
  const gone = write.without(text, place);
  assert.equal(text.slice(0, gone.from) + gone.insert + text.slice(gone.to), "a\n\nb");
});

test("Enter and Tab know lists", () => {
  assert.equal(doing(write.goOn, "- a|"), "- a\n- |");
  assert.equal(doing(write.goOn, "  9. a|b"), "  9. a\n  10. |b");
  assert.equal(doing(write.goOn, "- a\n- |"), "- a\n|");
  assert.equal(doing(write.goOn, "a|"), null);
  assert.equal(doing(write.goOn, "|- a"), null);
  assert.equal(doing((text, chosen) => write.shift(text, chosen, 1), "- a|"), "  - a|");
  assert.equal(doing((text, chosen) => write.shift(text, chosen, -1), "  - a|"), "- a|");
  assert.equal(doing((text, chosen) => write.shift(text, chosen, 1), "a|"), null);
});
