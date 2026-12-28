// The pages of `try/`, built the way users would get it. PAGE can name one that is served
// already, for browsers on another system.

import { join } from "node:path";
import process from "node:process";

export async function serve(): Promise<{ address: string; close: () => Promise<void> }> {
  const { PAGE } = process.env;
  if (PAGE) return { address: PAGE, close: () => Promise.resolve() };
  const { build, preview } = await import("vite");
  const root = join(import.meta.dirname, "../../try");
  const outDir = join(import.meta.dirname, "../../node_modules/.try-page");
  await build({ root, logLevel: "error", build: { outDir, emptyOutDir: true, rolldownOptions: { input: ["index.html", "parts.html", "charts.html"].map((file) => join(root, file)) } } });
  const server = await preview({
    root, build: { outDir }, preview: { port: 0, host: "127.0.0.1" },
  });
  return { address: server.resolvedUrls!.local[0]!, close: () => server.close() };
}
