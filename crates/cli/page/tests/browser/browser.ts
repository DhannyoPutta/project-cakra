// Drives a real browser for the tests, without a package: Chrome with its own protocol, and
// Firefox with WebDriver BiDi. Mouse, wheel and keys are real input and not made up inside
// the page.
//
// CHROME and FIREFOX can name the programs. Without FIREFOX, its tests are left out.

import { spawn, type ChildProcess } from "node:child_process";
import { mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import process from "node:process";

export type Browser = {
  name: string;
  open(address: string, width: number, height: number): Promise<void>;
  /** The value of an expression in the page. */
  js<T>(code: string): Promise<T>;
  mouse(kind: "down" | "up" | "move", x: number, y: number, button?: Button): Promise<void>;
  wheel(x: number, y: number, by: { x?: number; y?: number; ctrl?: boolean }): Promise<void>;
  key(name: string, shift?: boolean): Promise<void>;
  /** A letter with Ctrl. */
  control(letter: string): Promise<void>;
  picture(file: string): Promise<void>;
  close(): Promise<void>;
};

type Button = "left" | "middle";
type Json = Record<string, unknown>;

export const nap = (time: number) => new Promise((done) => setTimeout(done, time));

/** Sends commands and waits for the answer to each. */
class Line {
  #socket: WebSocket;
  #waiting = new Map<number, { done: (answer: Json) => void; fail: (why: Error) => void }>();
  #next = 0;
  /** What the browser tells without a question. */
  onEvent: (method: string) => void = () => {};

  private constructor(socket: WebSocket) {
    this.#socket = socket;
    socket.onmessage = (message) => {
      const answer = JSON.parse(String(message.data)) as Json;
      if (answer.id === undefined) return this.onEvent(String(answer.method));
      const waiting = this.#waiting.get(Number(answer.id));
      this.#waiting.delete(Number(answer.id));
      if (answer.error) waiting?.fail(new Error(JSON.stringify(answer)));
      else waiting?.done((answer.result ?? {}) as Json);
    };
  }

  static async to(address: string): Promise<Line> {
    const socket = new WebSocket(address);
    await new Promise((done, fail) => {
      socket.onopen = done;
      socket.onerror = () => fail(new Error(`no answer from ${address}`));
    });
    return new Line(socket);
  }

  ask(method: string, params: Json = {}): Promise<Json> {
    this.#next += 1;
    const id = this.#next;
    this.#socket.send(JSON.stringify({ id, method, params }));
    return new Promise((done, fail) => this.#waiting.set(id, { done, fail }));
  }
}

/** Starts a program and waits until it says where it listens. */
async function start(program: string, words: string[], settings = "") {
  const home = mkdtempSync(join(tmpdir(), "cakrawala-browser-"));
  writeFileSync(join(home, "user.js"), settings);
  const child = spawn(program, words.map((word) => word.replace("HOME", home)), {
    stdio: ["ignore", "ignore", "pipe"],
  });
  const address = await new Promise<string>((done, fail) => {
    let said = "";
    child.on("error", fail);
    child.on("exit", () => fail(new Error(`${program} ended: ${said}`)));
    child.stderr!.on("data", (part) => {
      said += String(part);
      const found = /listening on (ws:\S+)/i.exec(said);
      if (found) done(found[1]!);
    });
  });
  return { address, end: () => end(child, home) };
}

async function end(child: ChildProcess, home: string) {
  const isGone = new Promise((done) => child.on("exit", done));
  child.kill();
  await isGone;
  rmSync(home, { recursive: true, force: true, maxRetries: 10, retryDelay: 200 });
}

async function chrome(): Promise<Browser> {
  const { address, end } = await start(process.env.CHROME ?? "google-chrome", [
    "--headless=new", "--no-first-run", "--remote-debugging-port=0", "--user-data-dir=HOME",
    "about:blank",
  ]);
  const { host } = new URL(address);
  const tabs = (await (await fetch(`http://${host}/json`)).json()) as Json[];
  const tab = tabs.find((tab) => tab.type === "page")!;
  const line = await Line.to(String(tab.webSocketDebuggerUrl));
  // A window that nobody uses can lose the focus at any moment.
  await line.ask("Emulation.setFocusEmulationEnabled", { enabled: true });
  // Yes, leave the page. The tests know what they do.
  line.onEvent = (method) => {
    if (method === "Page.javascriptDialogOpening") void line.ask("Page.handleJavaScriptDialog", { accept: true });
  };
  await line.ask("Page.enable");
  let held = 0;
  return {
    name: "Chrome",
    async open(url, width, height) {
      const size = { width, height, deviceScaleFactor: 1, mobile: false };
      await line.ask("Emulation.setDeviceMetricsOverride", size);
      await line.ask("Page.navigate", { url });
      await nap(100);
    },
    async js<T>(expression: string) {
      const answer = await line.ask("Runtime.evaluate", {
        expression, returnByValue: true, awaitPromise: true,
      });
      if (answer.exceptionDetails) throw new Error(JSON.stringify(answer.exceptionDetails));
      return (answer.result as Json).value as T;
    },
    async mouse(kind, x, y, button = "left") {
      if (kind !== "move") held = kind === "down" ? { left: 1, middle: 4 }[button] : 0;
      const type = { down: "mousePressed", up: "mouseReleased", move: "mouseMoved" }[kind];
      // As from a real mouse, a move says which button is held.
      const which = kind !== "move" ? button : ({ 1: "left", 4: "middle" } as Record<number, string>)[held] ?? "none";
      const clickCount = kind === "move" ? 0 : 1;
      const event = { type, x, y, button: which, buttons: held, clickCount };
      await line.ask("Input.dispatchMouseEvent", event);
    },
    async wheel(x, y, by) {
      const event = { deltaX: by.x ?? 0, deltaY: by.y ?? 0, modifiers: by.ctrl ? 2 : 0 };
      await line.ask("Input.dispatchMouseEvent", { type: "mouseWheel", x, y, ...event });
    },
    async key(name, shift = false) {
      const codes: Record<string, number> = {
        Backspace: 8, Delete: 46, Tab: 9, Enter: 13, Escape: 27, ArrowLeft: 37, ArrowUp: 38, ArrowRight: 39, ArrowDown: 40,
        Shift: 16, F6: 117, End: 35,
      };
      // The numbers of other signs are those of keys such as the arrows.
      const isPlain = /^[\p{L}\d ]$/u.test(name);
      const windowsVirtualKeyCode = codes[name] ?? (isPlain ? name.toUpperCase().charCodeAt(0) : 190);
      const text = name === "Enter" ? "\r" : name.length === 1 ? name : undefined;
      const event = { key: name, windowsVirtualKeyCode, modifiers: shift ? 8 : 0 };
      const type = text === undefined ? "rawKeyDown" : "keyDown";
      await line.ask("Input.dispatchKeyEvent", { type, text, ...event });
      await line.ask("Input.dispatchKeyEvent", { type: "keyUp", ...event });
    },
    async control(letter) {
      const event = { key: letter, code: `Key${letter.toUpperCase()}`, modifiers: 2, windowsVirtualKeyCode: letter.toUpperCase().charCodeAt(0) };
      const commands = letter === "c" ? ["copy"] : [];
      await line.ask("Input.dispatchKeyEvent", { type: "rawKeyDown", commands, ...event });
      await line.ask("Input.dispatchKeyEvent", { type: "keyUp", ...event });
    },
    async picture(file) {
      const { data } = await line.ask("Page.captureScreenshot", { format: "png" });
      writeFileSync(file, Buffer.from(String(data), "base64"));
    },
    close: end,
  };
}

async function firefox(program: string): Promise<Browser> {
  const { address, end } = await start(program, [
    "--headless", "--no-remote", "--remote-debugging-port=0", "--profile", "HOME",
    // The wheel goes the same way as that of a user, or `overscroll-behavior` would do nothing.
    // It then only works where the window really is, which can be smaller than the page.
  ], 'user_pref("remote.events.async.wheel.enabled", true);');
  const line = await Line.to(`${address}/session`);
  const unhandledPromptBehavior = { default: "accept" };
  await line.ask("session.new", { capabilities: { alwaysMatch: { unhandledPromptBehavior } } });
  // The first tab belongs to Firefox itself, and tests may not touch it.
  const { context } = await line.ask("browsingContext.create", { type: "tab" });
  const act = (type: string, id: string, actions: Json[]) => {
    const parameters = type === "pointer" ? { parameters: { pointerType: "mouse" } } : {};
    const source = { type, id, ...parameters, actions };
    return line.ask("input.performActions", { context, actions: [source] });
  };
  const keys: Record<string, string> = {
    F6: "\uE036", Backspace: "\uE003", Delete: "\uE017",
    Tab: "\uE004", Enter: "\uE007", Escape: "\uE00C", ArrowLeft: "\uE012", ArrowUp: "\uE013",
    ArrowRight: "\uE014", ArrowDown: "\uE015", Shift: "\uE008", End: "\uE010",
  };
  return {
    name: "Firefox",
    async open(url, width, height) {
      await line.ask("browsingContext.setViewport", { context, viewport: { width, height } });
      await line.ask("browsingContext.navigate", { context, url, wait: "complete" });
    },
    async js<T>(expression: string) {
      // As JSON, because BiDi has its own way to write values.
      const answer = await line.ask("script.evaluate", {
        expression: `Promise.resolve(${expression}).then((value) => JSON.stringify(value))`,
        target: { context }, awaitPromise: true,
      });
      if (answer.type !== "success") throw new Error(JSON.stringify(answer));
      const { value } = answer.result as Json;
      return (value === undefined ? undefined : JSON.parse(String(value))) as T;
    },
    async mouse(kind, x, y, button = "left") {
      const which = { left: 0, middle: 1 }[button];
      const move = { type: "pointerMove", x: Math.round(x), y: Math.round(y) };
      const press = { type: kind === "down" ? "pointerDown" : "pointerUp", button: which };
      await act("pointer", "mouse", kind === "move" ? [move] : [move, press]);
    },
    async wheel(x, y, by) {
      const turn = { type: "scroll", x: Math.round(x), y: Math.round(y) };
      const control = "\uE009";
      if (by.ctrl) await act("key", "keys", [{ type: "keyDown", value: control }]);
      await act("wheel", "wheel", [{ ...turn, deltaX: by.x ?? 0, deltaY: by.y ?? 0 }]);
      if (by.ctrl) await act("key", "keys", [{ type: "keyUp", value: control }]);
    },
    async key(name, shift = false) {
      const value = keys[name] ?? name;
      const press = [{ type: "keyDown", value }, { type: "keyUp", value }];
      const shifted = "\uE008";
      const all = [{ type: "keyDown", value: shifted }, ...press, { type: "keyUp", value: shifted }];
      await act("key", "keys", shift ? all : press);
    },
    async control(letter) {
      const value = "\uE009";
      const press = [{ type: "keyDown", value: letter }, { type: "keyUp", value: letter }];
      await act("key", "keys", [{ type: "keyDown", value }, ...press, { type: "keyUp", value }]);
    },
    async picture(file) {
      const { data } = await line.ask("browsingContext.captureScreenshot", { context });
      writeFileSync(file, Buffer.from(String(data), "base64"));
    },
    close: end,
  };
}

export const browsers: { name: string; start: () => Promise<Browser> }[] = [
  { name: "Chrome", start: chrome },
];
const { FIREFOX } = process.env;
if (FIREFOX) browsers.push({ name: "Firefox", start: () => firefox(FIREFOX) });
