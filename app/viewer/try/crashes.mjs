// Which programs crashed in the boxes, as `viewer_try.exe` says it: `crashed TYPE CODE`, or `unwatched NUMBER` for one
// that it could not look at. The crash reporter of the browser always does it in the strict box (see `Inside` in
// `inside.cpp`), so it is counted and told. Everything else is a fault: the page, the browser, or a program that nobody watched.
const REPORTER = "crashpad-handler 80000003";

export class Crashes {
  seen = new Map();
  pages = 0;

  /// Whether this line was about a crash.
  hear(line) {
    const [, how, what] = /^(crashed|unwatched) (.+)$/.exec(line) ?? [];
    if (!how) return false;
    const name = how === "crashed" ? what : "one that nobody watched";
    this.seen.set(name, (this.seen.get(name) ?? 0) + 1);
    return true;
  }

  get reporter() { return this.seen.get(REPORTER) ?? 0; }
  get faults() { return [...this.seen].filter(([what]) => what !== REPORTER); }

  words(isStrict) {
    const lines = [`crash reporter of the browser: crashed ${this.reporter} times for ${this.pages} pages (known, nobody sees it)`];
    if (isStrict && this.pages && !this.reporter) lines.push("  It should have. Either Microsoft repaired it, or crashes are not seen here at all: look before you believe the rest.");
    lines.push(...this.faults.map(([what, many]) => `FAILED: crashed in the box: ${what}, ${many} times`));
    if (!this.faults.length) lines.push("page and browser: no crash");
    return lines;
  }
}
