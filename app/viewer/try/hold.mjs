// node hold.mjs FOLDER WALLS SCRIPT.PS1 : shows a plain page and runs a script about it, with our number.
import { execFileSync, spawn } from "node:child_process"; import { join } from "node:path"; import { plain } from "./pages.mjs";
const [folder, walls, script] = process.argv.slice(2);
const child = spawn(join(folder, "viewer-build/Release/viewer_try.exe"), ["show", "0", walls], { stdio: ["pipe", "pipe", "ignore"] });
const page = Buffer.from(plain), length = Buffer.alloc(8); length.writeBigUInt64LE(BigInt(page.length)); child.stdin.write(Buffer.concat([length, page])); child.stdin.write("place 24 40 1076 676 24 40 1076 676 1000\n");
child.stdout.once("data", (text) => { console.log(String(text).trim()); console.log(execFileSync("powershell.exe", ["-NoProfile", "-ExecutionPolicy", "Bypass", "-File", join(folder, "viewer/try", script), String(process.pid)], { encoding: "utf8" })); child.stdin.end(); child.on("exit", (code) => { console.log("ended with", code); process.exit(); }); });
