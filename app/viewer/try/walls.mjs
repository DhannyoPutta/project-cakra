// node walls.mjs FOLDER NAME WALLS [still|scripted|greedy|keys|click|probe|speed] : shows pages that try to get out, next to a server that hears
// everything, also connections that say nothing. WALLS is `none`, or some of rules,requests,script,switches,box,scripts.
import { spawn } from "node:child_process"; import dgram from "node:dgram"; import { copyFileSync, mkdirSync, readdirSync, rmSync } from "node:fs"; import net from "node:net"; import { join } from "node:path";
import { greedy, leaving, plain, scripted, still } from "./pages.mjs";
const [folder, name, walls, which = "still"] = process.argv.slice(2);
const packages = join(process.env.LOCALAPPDATA, "Packages"), wait = (ms) => new Promise((done) => setTimeout(done, ms));
const boxes = () => readdirSync(packages).filter((one) => one.startsWith("cakrawala.page."));
const heard = new Map(); const said = (line) => heard.set(line, (heard.get(line) ?? 0) + 1);
const ears = [];
for (let port = 48140; port <= 48145; port++) {
  const tcp = net.createServer((one) => {
    said(`${port} tcp connection`); one.on("error", () => {});
    one.on("data", (bytes) => { const first = bytes.toString("latin1").split("\r\n")[0]; said(`${port} ${/^[A-Z]+ \//.test(first) ? first : "bytes " + bytes.length}`); one.end("HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\nAccess-Control-Allow-Origin: *\r\nConnection: close\r\nContent-Length: 1\r\n\r\nx"); });
  });
  await new Promise((done, no) => tcp.once("error", no).listen(port, "127.0.0.1", done));
  const udp = dgram.createSocket("udp4").on("message", (bytes) => said(`${port} udp ${bytes.length}`)); await new Promise((done) => udp.bind(port, "127.0.0.1", done));
  ears.push(tcp, udp);
}
// What crashed in the boxes, as the viewer counts it. This one always does, see `Inside` in `inside.cpp`. All others are a fault.
const crashed = new Map(), KNOWN = "crashpad-handler 80000003";
process.on("exit", () => {
  for (const [what, many] of crashed) console.log(`crashed in the box: ${what}, ${many} times${what === KNOWN ? " (known, the user sees nothing of it)" : " NEW"}`);
  if (!crashed.size) console.log("crashed in the box: nothing");
});
const out = join(folder, "out", name); rmSync(out, { recursive: true, force: true }); mkdirSync(out, { recursive: true });

class Viewer {
  constructor(page, walls) {
    this.lines = []; this.wanted = []; this.begun = performance.now();
    this.child = spawn(join(folder, "viewer-build/Release/viewer_try.exe"), ["show", "0", walls], { stdio: ["pipe", "pipe", "ignore"] });
    this.ended = new Promise((done) => this.child.on("exit", done));
    this.child.stdin.on("error", () => {});
    let rest = ""; this.child.stdout.setEncoding("utf8").on("data", (text) => { rest += text; const lines = rest.split("\n"); rest = lines.pop(); for (const line of lines) this.hear(line); });
    const bytes = Buffer.from(page), length = Buffer.alloc(8); length.writeBigUInt64LE(BigInt(bytes.length)); this.child.stdin.write(Buffer.concat([length, bytes])); this.say("place 24 40 1076 676 24 40 1076 676 1000");
  }
  say(line) { this.child.stdin.write(line + "\n"); }
  hear(line) { if (line.startsWith("answer ")) this.wanted.shift()?.(line.slice(7)); else if (/^(crashed|unwatched) /.test(line)) { const what = line.replace("crashed ", ""); crashed.set(what, (crashed.get(what) ?? 0) + 1); } else { this.lines.push(line); this.told?.(line); } }
  shown() { return new Promise((done) => { const seen = () => this.lines.find((one) => /^(shown|problem|ended)/.test(one)); if (seen()) return done(seen()); this.told = () => seen() && done(seen()); setTimeout(() => done("nothing after 15 s"), 15000); }); }
  tool(method, words) { return new Promise((done) => { this.wanted.push(done); this.say(`tool ${method} ${JSON.stringify(words)}`); setTimeout(() => done("no answer"), 6000); }); }
  async ask(code) { const said = await this.tool("Runtime.evaluate", { expression: code, returnByValue: true, awaitPromise: true }); try { return JSON.parse(said).result.value; } catch { return said; } }
  async click() { for (const type of ["mousePressed", "mouseReleased"]) await this.tool("Input.dispatchMouseEvent", { type, x: 60, y: 20, button: "left", buttons: type === "mousePressed" ? 1 : 0, clickCount: 1 }); }
  async end() { this.child.stdin.end(); await Promise.race([this.ended, wait(8000).then(() => this.child.kill())]); }
}

if (which === "probe") {
  process.env.PROBE = `"${process.env.USERPROFILE}" ${process.env.NEAR ?? "127.0.0.1"} ${process.pid}`;
  const viewer = new Viewer(plain, walls + ",probe"); const said = await Promise.race([new Promise((done) => viewer.wanted.push(done)), wait(40000)]);
  await wait(500); console.log(String(said).replaceAll("|", "\n")); console.log("heard:", [...heard.keys()].join(", ") || "nothing"); await viewer.end(); process.exit();
}
if (which === "keys") {
  const viewer = new Viewer(plain, walls); console.log(await viewer.shown()); await wait(800); const state = () => viewer.ask("document.hasFocus() + ' ' + document.activeElement.outerHTML.slice(-12)");
  const key = async (name, code, modifiers = 0) => { for (const type of ["rawKeyDown", "keyUp"]) await viewer.tool("Input.dispatchKeyEvent", { type, key: name, code: name, windowsVirtualKeyCode: code, nativeVirtualKeyCode: code, modifiers }); await wait(200); };
  viewer.say("focus forward"); await wait(700); console.log("after focus forward:", viewer.lines.join(","), await state());
  for (let i = 0; i < 3; i++) { await key("Tab", 9); console.log("tab:", viewer.lines.join(","), await state()); }
  viewer.say("who"); viewer.say("focus back"); await wait(500); viewer.say("who"); await wait(200); console.log("focus back:", viewer.lines.join(","), await state());
  viewer.say("focus app"); viewer.say("who"); await wait(300); viewer.say("press"); await wait(700); viewer.say("who"); await wait(300); console.log("clicked:", viewer.lines.slice(-7).join(","), await state());
  await viewer.end(); process.exit();
}
if (which === "greedy") {
  for (const [one, page] of Object.entries(greedy)) {
    const viewer = new Viewer(page, walls); const how = await viewer.shown(), ms = Math.round(performance.now() - viewer.begun); await wait(3000); viewer.say("who"); await wait(400);
    const begun = performance.now(); await viewer.end(); console.log(`${one}: ${how} after ${ms} ms, then ${viewer.lines.slice(1).join(",").slice(0, 200)}; ended in ${Math.round(performance.now() - begun)} ms`);
  }
  console.log(`left: ${boxes().length} boxes`); process.exit();
}
if (which === "speed") {
  const all = [];
  for (let i = 0; i < 5; i++) { const viewer = new Viewer(plain, walls); await viewer.shown(); all.push(Math.round(performance.now() - viewer.begun)); await viewer.end(); }
  console.log(`${walls}: ${all.sort((a, b) => a - b)[2]} ms of ${all}`); process.exit();
}
if (which === "click") {
  const viewer = new Viewer(still.link, walls); console.log(await viewer.shown()); await wait(1500);
  console.log(await viewer.ask("document.visibilityState + ' ' + innerWidth + 'x' + innerHeight + ' ' + document.elementFromPoint(60, 20)?.outerHTML.slice(0, 60) + ' focus ' + document.hasFocus()"));
  for (const type of ["mouseMoved", "mousePressed", "mouseReleased"]) console.log(type, await viewer.tool("Input.dispatchMouseEvent", { type, x: 60, y: 20, button: type === "mouseMoved" ? "none" : "left", buttons: type === "mousePressed" ? 1 : 0, clickCount: type === "mouseMoved" ? 0 : 1 }));
  await wait(1500); console.log(await viewer.ask("location.href"), [...heard.keys()].join(",")); await viewer.end(); process.exit();
}
const pages = which === "still" ? { plain, ...still } : { scripted, leaving };
for (const [one, page] of Object.entries(pages)) {
  const before = new Map(heard), viewer = new Viewer(page, walls);
  const how = await viewer.shown(), ms = Math.round(viewer.begun ? performance.now() - viewer.begun : 0);
  let more = "";
  if (how === "shown") {
    await wait(one === "tags" ? 2500 : 1200); await viewer.click(); await wait(one === "scripted" ? 4500 : 900);
    more = one === "scripted" ? await viewer.ask("JSON.stringify(told)") : await viewer.ask("location.href + ' ' + document.body.innerText.slice(0, 30)");
    for (const box of boxes()) try { copyFileSync(join(packages, box, "AC/net.json"), join(out, `${one}.json`)); } catch {}
  }
  await viewer.end();
  const news = [...heard].filter(([line, many]) => many !== before.get(line)).map(([line]) => line);
  console.log(`${one}: ${how} after ${ms} ms, ${news.length ? "HEARD " + news.join(", ") : "heard nothing"}${viewer.lines.length > 1 ? ` [${viewer.lines}]` : ""}\n   ${String(more).replaceAll('","', '"\n   "').slice(0, 2500)}`);
}
console.log(`left: ${boxes().length} boxes`);
for (const one of ears) one.close(); process.exit();
