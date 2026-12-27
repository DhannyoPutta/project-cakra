// Builds the page as one file, which goes into the program. The second file says which script
// and which styles the page may use, by their fingerprints, so the browser runs nothing else.

import { createHash } from "node:crypto";
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { defineConfig, type Plugin } from "vite";

/** What is packed into the page. Its licence asks that this text goes along with it. */
const PACKED = [
  "react", "react-dom", "scheduler", "@xterm/xterm", "@xterm/addon-fit", "@xterm/addon-webgl",
  "@codemirror/autocomplete", "@codemirror/commands", "@codemirror/lang-python", "@codemirror/lang-sql",
  "@codemirror/language", "@codemirror/legacy-modes", "@codemirror/state", "@codemirror/streamparser",
  "@codemirror/view", "@lezer/common", "@lezer/highlight", "@lezer/lr", "@lezer/python",
  "@marijn/find-cluster-break", "crelt", "katex", "style-mod", "w3c-keyname",
];

/** Letters with a licence of their own, which the package leaves out. */
const LETTERS = join(import.meta.dirname, "licences/katex-fonts.txt");

function licences(): string {
  const byText = new Map<string, string[]>();
  for (const name of PACKED) {
    const file = join(import.meta.dirname, "node_modules", name, "LICENSE");
    const text = readFileSync(file, "utf8").trim();
    byText.set(text, [...(byText.get(text) ?? []), name]);
  }
  byText.set(readFileSync(LETTERS, "utf8").trim(), ["the letters of katex"]);
  return [...byText].map(([text, names]) => `${names.join(", ")}:\n\n${text}`).join("\n\n");
}

/** The page brings the letters itself (`story/equations.ts`), so the styles load none. */
const noLetters: Plugin = {
  name: "no-letters",
  enforce: "pre",
  transform: (code, file) =>
    file.endsWith("/katex.css") ? { code: code.replace(/@font-face\s*{[^}]*}/g, ""), map: null } : null,
};

const oneFile: Plugin = {
  name: "one-file",
  enforce: "post",
  generateBundle(_, bundle) {
    const files = Object.values(bundle);
    const script = files.find((file) => file.type === "chunk")!.code
      // Neither can end or change the element that the code is in.
      .replaceAll("</script", "<\\/script")
      .replaceAll("<!--", "<\\!--")
      .trim();
    const styles = String(
      files.find((file) => file.type === "asset" && file.fileName.endsWith(".css"))!.source,
    ).trim();
    const page = files.find((file) => file.fileName === "index.html")!;
    const html = String(page.source)
      .replace(/\s*<script[^>]*><\/script>/, "")
      .replace(/<link rel="stylesheet"[^>]*>/, () => `<style>${styles}</style>`)
      .replace("</body>", () => `  <script type="module">${script}</script>\n  </body>`);
    const print = (text: string) => createHash("sha256").update(text).digest("base64");
    const policy = `script-src 'sha256-${print(script)}'; style-src 'sha256-${print(styles)}'`;
    for (const file of files) delete bundle[file.fileName];
    this.emitFile({ type: "asset", fileName: "page.html", source: html.replace("</head>", () => `  <!--\n${licences()}\n-->\n  </head>`) });
    this.emitFile({ type: "asset", fileName: "policy.txt", source: policy });
  },
};

export default defineConfig({
  plugins: [noLetters, oneFile],
  build: { modulePreload: false, cssCodeSplit: false, assetsInlineLimit: 0 },
});
