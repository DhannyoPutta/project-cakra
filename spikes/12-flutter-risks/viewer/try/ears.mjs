// node ears.mjs FILE : hears everything that arrives on ports 48140 to 48145, also a connection that says nothing.
import { appendFileSync, writeFileSync } from "node:fs"; import net from "node:net"; import dgram from "node:dgram";
const file = process.argv[2]; writeFileSync(file, "");
const said = (line) => appendFileSync(file, line + "\n");
for (let port = 48140; port <= 48145; port++) {
  net.createServer((one) => {
    said(`${port} tcp connection`);
    one.on("error", () => {});
    one.on("data", (bytes) => { const first = bytes.toString("latin1").split("\r\n")[0]; said(`${port} ${/^[A-Z]+ \//.test(first) ? first : "bytes " + bytes.length}`); one.end("HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\nAccess-Control-Allow-Origin: *\r\nConnection: close\r\nContent-Length: 1\r\n\r\nx"); });
  }).listen(port, "127.0.0.1", () => said(`${port} listens`));
  dgram.createSocket("udp4").on("message", (bytes) => said(`${port} udp ${bytes.length}`)).on("error", () => {}).bind(port, "127.0.0.1");
}
setTimeout(() => process.exit(), 90000);
