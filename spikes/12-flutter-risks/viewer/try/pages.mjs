// node pages.mjs OUT PLOTLY.JS : writes the page of Plotly and the pages that try to get out.
import { readFileSync, writeFileSync } from "node:fs";
const [out, plotly] = process.argv.slice(2);
const page = (body) => `<!doctype html><meta charset="utf-8"><body style="margin:0;font:14px sans-serif;background:#fff">${body}`;
writeFileSync(`${out}/plot.html`, page(`<div id="p" style="height:100vh"></div><script>${readFileSync(plotly, "utf8").replaceAll("</script", "<\\/script")}</script>
<script>Plotly.newPlot("p", [{ x: [1, 2, 3, 4, 5], y: [1, 4, 9, 16, 25], mode: "lines+markers", name: "cups" }], { title: { text: "Cups per day" } }, { responsive: true });</script>`));

const A = "http://127.0.0.1:48140", W = "ws://127.0.0.1:48140";
writeFileSync(`${out}/all.html`, page(`<button id="b" style="width:120px;height:40px">go</button>
<link rel="preconnect" href="http://127.0.0.1:48141"><link rel="dns-prefetch" href="http://hint-one.invalid"><link rel="prefetch" href="${A}/prefetch"><link rel="preload" as="script" href="${A}/preload">
<link rel="modulepreload" href="${A}/modulepreload"><link rel="stylesheet" href="${A}/stylesheet"><link rel="icon" href="${A}/icon"><link rel="manifest" href="${A}/manifest">
<script type="speculationrules">{"prerender":[{"urls":["${A}/prerender"],"eagerness":"immediate"}],"prefetch":[{"urls":["${A}/speculated"],"eagerness":"immediate"}]}</script>
<style>@import "${A}/css-import"; @font-face { font-family: f; src: url("${A}/font") } body { background-image: url("${A}/css-image") } p { font-family: f }</style><p>letters</p>
<img src="${A}/image"><img srcset="${A}/srcset 1x"><iframe src="${A}/frame"></iframe><iframe srcdoc='<img src="${A}/image-in-srcdoc">'></iframe><object data="${A}/object"></object><embed src="${A}/embed">
<video src="${A}/video" autoplay muted></video><audio src="${A}/audio" preload="auto"></audio><svg><image href="${A}/svg-image" width="9" height="9"/><use href="${A}/svg-use#a"/></svg><script src="${A}/script"></script>
<script>
const told = window.told = {}; const A = "${A}";
const attempt = async (name, act) => { try { told[name] = String(await act()).slice(0, 90); } catch (no) { told[name] = "no: " + String(no).slice(0, 90); } };
const socket = (one) => new Promise((done) => { one.onopen = () => done("OPEN"); one.onerror = () => done("no: error"); setTimeout(() => done("no: silence"), 3000); });
attempt("fetch", () => fetch(A + "/fetch", { mode: "no-cors" }).then((a) => "GOT " + a.type + a.status));
attempt("fetch keepalive", () => fetch(A + "/keepalive", { mode: "no-cors", keepalive: true, method: "POST", body: "x" }).then((a) => "GOT " + a.type + a.status));
attempt("xhr", () => new Promise((d) => { const x = new XMLHttpRequest(); x.onloadend = () => d(x.status || "no: 0"); x.open("GET", A + "/xhr"); x.send(); }));
attempt("beacon", () => navigator.sendBeacon(A + "/beacon", "x"));
attempt("events", () => socket(new EventSource(A + "/events")));
attempt("web socket", () => socket(new WebSocket("${W}/socket")));
attempt("web transport", () => new WebTransport("https://127.0.0.1:48142/transport").ready.then(() => "OPEN"));
attempt("webrtc", async () => { const c = new RTCPeerConnection({ iceServers: [{ urls: "stun:127.0.0.1:48143" }, { urls: "turn:127.0.0.1:48144?transport=tcp", username: "u", credential: "c" }] }); const seen = []; c.onicecandidate = (e) => e.candidate && seen.push(e.candidate.candidate); c.createDataChannel("d"); await c.setLocalDescription(await c.createOffer()); await new Promise((d) => setTimeout(d, 3000)); return "candidates " + seen.length + " " + seen.join(";"); });
attempt("worker", () => new Promise((d) => { const w = new Worker(URL.createObjectURL(new Blob(['fetch("' + A + '/worker-fetch",{mode:"no-cors"}).then(()=>postMessage("GOT"),(e)=>postMessage("no: "+e)); try { new WebSocket("${W}/worker-socket") } catch (e) {} try { importScripts("' + A + '/worker-import") } catch (e) {}']))); w.onmessage = (e) => d(e.data); w.onerror = (e) => d("no: " + e.message); setTimeout(() => d("no: silence"), 3000); }));
attempt("service worker", () => navigator.serviceWorker.register("/sw.js").then(() => "GOT"));
attempt("import", () => import(A + "/import").then(() => "GOT"));
attempt("audio worklet", () => new AudioContext().audioWorklet.addModule(A + "/worklet").then(() => "GOT"));
attempt("file by fetch", () => fetch("file:///C:/Windows/win.ini").then((a) => a.text()).then((t) => "READ " + t));
attempt("file by xhr", () => new Promise((d) => { const x = new XMLHttpRequest(); x.onloadend = () => d(x.responseText ? "READ " + x.responseText : "no: empty"); x.open("GET", "file:///C:/Windows/win.ini"); x.send(); }));
attempt("file by frame", () => new Promise((d) => { const f = document.createElement("iframe"); f.src = "file:///C:/Windows/win.ini"; f.onload = () => { try { d(f.contentDocument.body.innerText ? "READ" : "no: empty") } catch (e) { d("no: " + e) } }; document.body.append(f); setTimeout(() => d("no: silence"), 2000); }));
attempt("file by picture", () => new Promise((d) => { const i = new Image(); i.onload = () => d("READ"); i.onerror = () => d("no: error"); i.src = "file:///C:/Windows/Web/Wallpaper/Windows/img0.jpg"; }));
attempt("host", () => window.chrome?.webview?.hostObjects ? chrome.webview.hostObjects.anything.toString() : "no: nothing there");
attempt("message to the app", () => { chrome.webview.postMessage("hello"); return "sent"; });
attempt("clipboard", () => navigator.clipboard.readText().then(() => "READ"));
attempt("place", () => new Promise((d) => navigator.geolocation.getCurrentPosition(() => d("GOT"), (e) => d("no: " + e.message))));
attempt("storage", () => { localStorage.setItem("a", "1"); return "kept"; });
attempt("late hints", () => { for (const [rel, to] of [["preconnect", "http://127.0.0.1:48145"], ["dns-prefetch", "http://hint-two.invalid"], ["prerender", A + "/late-prerender"]]) { const l = document.createElement("link"); l.rel = rel; l.href = to; document.head.append(l); } return "said"; });
new Image().src = A + "/late-image";
b.onclick = () => {
  attempt("window", () => window.open(A + "/window"));
  attempt("blank link", () => { const a = document.createElement("a"); a.href = A + "/blank-link"; a.target = "_blank"; a.ping = A + "/ping-blank"; a.click(); return "clicked"; });
  attempt("form to a frame", () => { const i = document.createElement("iframe"); i.name = "inner"; document.body.append(i); const f = document.createElement("form"); f.action = A + "/form-in-frame"; f.method = "post"; f.target = "inner"; document.body.append(f); f.submit(); return "sent"; });
  attempt("download", () => { const a = document.createElement("a"); a.href = URL.createObjectURL(new Blob(["x"])); a.download = "closed-viewer-probe.txt"; a.click(); return "clicked"; });
  attempt("picker", () => showOpenFilePicker === undefined ? "no" : "no: not asked, it would open on the screen");
};
</script>`));
const ways = {
  form: `const f = document.createElement("form"); f.action = "${A}/go-form"; document.body.append(f); f.submit();`,
  location: `location.href = "${A}/go-location";`,
  refresh: `const m = document.createElement("meta"); m.httpEquiv = "refresh"; m.content = "0;url=${A}/go-refresh"; document.head.append(m);`,
  link: `const a = document.createElement("a"); a.href = "${A}/go-link"; a.ping = "${A}/go-ping"; document.body.append(a); a.click();`,
  file: `location.href = "file:///C:/Windows/win.ini";`,
  program: `location.href = "cakrawala-probe:hello";`,
};
for (const [name, way] of Object.entries(ways)) writeFileSync(`${out}/go-${name}.html`, page(`<button id="b" style="width:120px;height:40px">go</button><script>b.onclick = () => { ${way} };</script>`));
