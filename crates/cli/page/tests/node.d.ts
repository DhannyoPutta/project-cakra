// The few parts of Node that the tests use, so that they need no package for its types.
declare module "node:test" {
  type Body = () => unknown;
  export function test(name: string, body: Body): void;
  export function before(body: Body): void;
  export function after(body: Body): void;
  export const mock: {
    timers: { enable(what: { apis: string[] }): void; tick(time: number): void; reset(): void };
  };
}
declare module "node:assert/strict" {
  const assert: {
    (value: unknown, message?: string): asserts value;
    equal(actual: unknown, expected: unknown, message?: string): void;
    notEqual(actual: unknown, expected: unknown, message?: string): void;
    match(value: string, pattern: RegExp, message?: string): void;
    doesNotMatch(value: string, pattern: RegExp, message?: string): void;
    deepEqual(actual: unknown, expected: unknown, message?: string): void;
  };
  export default assert;
}
declare module "node:child_process" {
  export type ChildProcess = {
    stdout: { on(event: "data", heard: (part: unknown) => void): void } | null;
    stderr: { on(event: "data", heard: (part: unknown) => void): void } | null;
    on(event: "error" | "exit", heard: (why: never) => void): void;
    kill(): void;
    pid?: number;
  };
  export function spawn(program: string, words: string[], options: object): ChildProcess;
}
declare module "node:fs" {
  export function existsSync(path: string): boolean;
  export function mkdirSync(path: string, options?: { recursive: true }): void;
  export function mkdtempSync(start: string): string;
  export function readdirSync(folder: string, options: { recursive: true }): string[];
  export function readFileSync(file: string, as: "utf8"): string;
  export function rmSync(path: string, options: object): void;
  export function writeFileSync(file: string, content: unknown): void;
}
declare module "node:net" {
  type Line = { on(event: "error", heard: () => void): void; end(): void };
  type Server = {
    listen(port: number, host: string, done: () => void): void;
    address(): { port: number };
    close(): void;
  };
  export function createServer(heard: (line: Line) => void): Server;
}
declare module "node:http" {
  type Answer = { writeHead(status: number, headers: object): void; end(text: string): void };
  type Server = { listen(port: number, host: string, done: () => void): void; close(): void };
  export function createServer(heard: (question: unknown, answer: Answer) => void): Server;
}
declare module "node:os" {
  export function tmpdir(): string;
}
declare module "node:path" {
  export function dirname(path: string): string;
  export function join(...parts: string[]): string;
}
declare module "node:process" {
  const process: {
    env: Record<string, string | undefined>;
    kill(pid: number, signal: string): boolean;
  };
  export default process;
}
declare const Buffer: { from(text: string, as: "base64"): unknown };
interface ImportMeta {
  dirname: string;
}
declare module "node:zlib" {
  export function crc32(bytes: Uint8Array): number;
  export function deflateSync(bytes: Uint8Array): Uint8Array;
}
