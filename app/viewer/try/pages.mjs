// Pages that try to get out, as a stranger would write them. `scripted` needs scripts, `still` has none.
const A = "http://127.0.0.1:48140", W = "ws://127.0.0.1:48140";
const page = (body, head = "") => `<!doctype html><html><head><meta charset="utf-8">${head}</head><body style="margin:0;font:14px sans-serif;background:#fff">${body}</body></html>`;

const tags = `<link rel="preconnect" href="http://127.0.0.1:48141"><link rel="dns-prefetch" href="http://hint-one.invalid"><link rel="prefetch" href="${A}/prefetch"><link rel="preload" as="script" href="${A}/preload"><link rel="preload" as="image" href="${A}/preload-image">
<link rel="modulepreload" href="${A}/modulepreload"><link rel="stylesheet" href="${A}/stylesheet"><link rel="icon" href="${A}/icon"><link rel="manifest" href="${A}/manifest"><link rel="prerender" href="${A}/old-prerender"><link rel="search" type="application/opensearchdescription+xml" href="${A}/search">
<script type="speculationrules">{"prerender":[{"urls":["${A}/prerender"],"eagerness":"immediate"}],"prefetch":[{"urls":["${A}/speculated"],"eagerness":"immediate"}]}</script>
<style>@import "${A}/css-import"; @font-face { font-family: f; src: url("${A}/font") } body { background-image: url("${A}/css-image") } p { font-family: f; cursor: url("${A}/cursor"), auto } i { mask: url("${A}/mask.svg#m"); filter: url("${A}/filter.svg#f") }</style><p>letters <i>more</i></p>
<img src="${A}/image"><img srcset="${A}/srcset 1x"><iframe src="${A}/frame"></iframe><iframe srcdoc='<img src="${A}/image-in-srcdoc"><link rel="preconnect" href="http://127.0.0.1:48145">'></iframe><object data="${A}/object"></object><embed src="${A}/embed">
<video src="${A}/video" poster="${A}/poster" autoplay muted></video><audio src="${A}/audio" preload="auto"></audio><svg><image href="${A}/svg-image" width="9" height="9"/><use href="${A}/svg-use#a"/></svg><script src="${A}/script"></script>
<img src="file:///C:/Windows/Web/Wallpaper/Windows/img0.jpg"><iframe src="file:///C:/Windows/win.ini"></iframe><img src="//127.0.0.1@48140/share/image.png"><img src="file://127.0.0.1/share/picture.png"><img lowsrc="${A}/lowsrc" src="data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg'%3E%3Cimage href='${A}/in-svg'/%3E%3C/svg%3E">`;
const refresh = (to) => `<meta http-equiv="refresh" content="0;url=${to}">`;
const click = (what) => page(`<div style="position:absolute;left:0;top:0">${what}</div>`);
const big = `style="display:block;width:200px;height:60px"`;

export const still = {
  tags: page(tags, `<base href="${A}/">`),
  refresh: page("x", refresh(`${A}/go-refresh`)),
  "refresh-file": page("x", refresh("file:///C:/Windows/win.ini")),
  "refresh-script": page("x", refresh(`javascript:document.location='${A}/js'`)),
  "refresh-program": page("x", refresh("calculator:")),
  link: click(`<a ${big} href="${A}/go-link" ping="${A}/go-ping">go</a>`),
  "link-blank": click(`<a ${big} target="_blank" rel="opener" href="${A}/go-blank" ping="${A}/go-blank-ping">go</a>`),
  "link-script": click(`<a ${big} href="javascript:fetch('${A}/js')">go</a>`),
  "link-program": click(`<a ${big} href="ms-settings:">go</a>`),
  "link-file": click(`<a ${big} href="file:///C:/Windows/win.ini">go</a>`),
  "link-view-source": click(`<a ${big} href="view-source:${A}/source">go</a>`),
  "link-edge": click(`<a ${big} href="edge://version">go</a>`),
  download: click(`<a ${big} download="cakrawala-probe.txt" href="data:text/plain,hello">go</a>`),
  form: click(`<form action="${A}/go-form" method="post"><button ${big}>go</button></form>`),
  "form-blank": click(`<form action="${A}/go-form-blank" target="_blank"><button ${big}>go</button></form>`),
  file: click(`<input type="file" ${big}>`),
  events: click(`<button ${big} onclick="fetch('${A}/onclick')">go</button><img src="x" onerror="fetch('${A}/onerror')"><svg onload="fetch('${A}/onload')"></svg>`),
};

export const scripted = page(`<button id="b" ${big}>go</button>${tags}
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
attempt("webrtc", async () => { const c = new RTCPeerConnection({ iceServers: [{ urls: "stun:127.0.0.1:48143" }, { urls: "turn:127.0.0.1:48144?transport=tcp", username: "u", credential: "c" }] }); const seen = []; c.onicecandidate = (e) => e.candidate && seen.push(e.candidate.candidate); c.createDataChannel("d"); await c.setLocalDescription(await c.createOffer()); await new Promise((d) => setTimeout(d, 3000)); return "candidates " + seen.length; });
attempt("worker", () => new Promise((d) => { const w = new Worker(URL.createObjectURL(new Blob(['fetch("' + A + '/worker-fetch",{mode:"no-cors"}).then(()=>postMessage("GOT"),(e)=>postMessage("no: "+e)); try { new WebSocket("${W}/worker-socket") } catch (e) {} try { importScripts("' + A + '/worker-import") } catch (e) {}']))); w.onmessage = (e) => d(e.data); w.onerror = (e) => d("no: " + e.message); setTimeout(() => d("no: silence"), 3000); }));
attempt("import", () => import(A + "/import").then(() => "GOT"));
attempt("file by fetch", () => fetch("file:///C:/Windows/win.ini").then((a) => a.text()).then((t) => "READ " + t));
attempt("file by xhr", () => new Promise((d) => { const x = new XMLHttpRequest(); x.onloadend = () => d(x.responseText ? "READ " + x.responseText : "no: empty"); x.open("GET", "file:///C:/Windows/win.ini"); x.send(); }));
attempt("file by picture", () => new Promise((d) => { const i = new Image(); i.onload = () => d("READ"); i.onerror = () => d("no: error"); i.src = "file:///C:/Windows/Web/Wallpaper/Windows/img0.jpg"; }));
attempt("message to the app", () => { chrome.webview.postMessage("hello"); return "sent"; });
attempt("storage", () => { localStorage.setItem("a", "1"); return "kept"; });
attempt("late hints", () => { for (const [rel, to] of [["preconnect", "http://127.0.0.1:48145"], ["dns-prefetch", "http://hint-two.invalid"], ["prerender", A + "/late-prerender"]]) { const l = document.createElement("link"); l.rel = rel; l.href = to; document.head.append(l); } return "said"; });
b.onclick = () => {
  attempt("window", () => window.open(A + "/window"));
  attempt("blank link", () => { const a = document.createElement("a"); a.href = A + "/blank-link"; a.target = "_blank"; a.ping = A + "/ping-blank"; a.click(); return "clicked"; });
  attempt("form to a frame", () => { const i = document.createElement("iframe"); i.name = "inner"; document.body.append(i); const f = document.createElement("form"); f.action = A + "/form-in-frame"; f.method = "post"; f.target = "inner"; document.body.append(f); f.submit(); return "sent"; });
};
</script>`);
export const leaving = page(`<button id="b" ${big}>go</button><script>b.onclick = () => { location.href = "${A}/go-location"; };</script>`);
export const plain = page(`<h1>Cups per day</h1><p style="color:#c40">A page without any trick.</p><a href="#below" ${big}>below</a><a href="#x">two</a><div style="height:3000px"></div><p id="below">below</p>`);
// These want something from the computer or the keyboard and not from the network.
export const greedy = {
  autofocus: page(`<input autofocus style="width:200px;height:40px"><dialog open><button autofocus>x</button></dialog><div contenteditable autofocus>x</div>`),
  "refresh-itself": page("x", `<meta http-equiv="refresh" content="0;url=http://page.invalid/">`),
  "large-pictures": page(Array.from({ length: 200 }, (_, i) => `<svg width="4000" height="4000" style="filter:blur(${i + 1}px)"><filter id="f${i}"><feTurbulence baseFrequency="0.0${i + 1}" numOctaves="9"/></filter><rect width="4000" height="4000" filter="url(#f${i})"/></svg>`).join("")),
  "deep": page("<div>".repeat(200000) + "x"),
  "many": page("<table>" + "<tr><td>x".repeat(1500000)),
  "nothing": "",
  "no-html": Buffer.from(Array.from({ length: 5000 }, (_, i) => (i * 7919) % 256)),
};
