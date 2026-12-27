declare module "*.css";

interface ImportMeta {
  /** Vite puts the content of the files here (`vite.config.ts`). */
  glob(files: string, how: { query: "?inline"; import: "default"; eager: true }): Record<string, string>;
}
