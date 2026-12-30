# Mark 9, the closed viewer: passes, with one weak point

Run on 31 December 2026 on Windows 11, with WebView2 159.0.4402.78, Flutter 3.50.4 and Plotly 4.4.0 (MIT). All of it off screen. Input came through the test tool of the browser, not from the mouse of the owner.

**The page of Plotly works.** It lies whole in one file of 4.7 MB. Pointing at the third point shows `(3, 9)`, which is right. Drawing a rectangle zooms from 0.76–5.24 to 2.70–3.30. The page follows a new size.

**Nothing got out.** A second page tried about 40 ways out, and six more pages tried to leave by a form, an address, a refresh, a link, a file and another program. A server of the test listened on six ports, for bare connections and UDP too.

| Walls | What the server heard |
| --- | --- |
| none | everything it could hear: 31 requests with a name, two early connections (`preconnect`), WebRTC over UDP and TCP, and form, address, refresh, link and `ping` |
| all | **nothing, not one connection.** The log of the browser itself shows no byte sent |
| only the rules in the page's answer (CSP) and refusing each request | `prerender`, speculated `prefetch`, `preconnect`, WebRTC over UDP and TCP |
| only refusing each request | the same, and web sockets, also from a worker, and `ping` |
| only the switches of the browser | nothing |
| only taking WebRTC away by a script | all but WebRTC |

Reading a file failed in all four ways that were tried, also without walls. Clipboard, place, storage, new windows, downloads and other programs were refused. Nothing in the app listens to the page. The test was not connected to a board, so there was no key to look for. In the app the key must stay out of the page and of the folder of the viewer.

## The weak point

`preconnect` and `prerender` are stopped only by switches such as `--host-resolver-rules`. **Microsoft says that apps should not use such switches in production, because they can change at any time**, and WebView2 updates itself. This happened here already: the first name of the switch for WebRTC did nothing, and five packets got out. WebRTC has a second wall now, the other two have none.

Before the real app, one of these has to be added:

1. The viewer as a program of its own in an AppContainer without the right to use the network. Then Windows itself refuses, whatever the browser does. This looks best, and was not tried.
2. At least this same test at every start: a hidden page tries the ways out first, and the viewer stays shut if anything is heard.

Whoever can set the environment or the registry of the user can add switches too. That is somebody who can run programs already.

## The rest

- **Flutter can draw nothing over the page.** The page has a window of its own above that of Flutter. Menus of the app must not open there, or the viewer hides first. Another way to embed WebView2 (visual hosting) allows it and needs more code for input and drawing. How both look together was not seen: Windows puts no picture together for a window off screen.
- **It moves with the window**, because it is a part of it. A new size was right after 0.7 s, the first time that was looked at.
- **Closing** leaves no process and no folder, also when the app closes with the page open. If the app is killed, the browser ends too, but its temporary folder stays. The app has to clear old ones when it starts.
- **A picture of the chart cannot be saved** with the button of Plotly, because downloads are shut.
- **Inner frames** (`srcdoc`, `about:blank`) are refused as well. Some pages may need them.
- **Memory:** 170 MB in 6 processes, only while a page is shown.
- **Size:** 368 lines of C++ and 83 of Dart. No package of others for Dart or Flutter. Built in are two headers and a small library of Microsoft that finds WebView2, under a BSD licence of three clauses. Its text has to come with the app.

## Other systems, from documentation only

- **Mac:** `WKWebView`, with `WKURLSchemeHandler` for the page and `WKContentRuleList` to block the rest. There is no known switch against WebRTC, so the script would be the only wall. A process without the right to use the network would be better there too.
- **Linux:** WebKitGTK can turn WebRTC off (`enable-webrtc`), takes a proxy (`set_proxy_settings`) and has filters. The viewer as a process in a network namespace of its own would stop everything.

Not tested: a Mac, Linux, other versions of WebView2, screens with other scaling, a touchpad, and a page that attacks the browser itself.

## Again

`bash try/build.sh KIT PLOTLY.JS`, with the unpacked packages `Microsoft.Web.WebView2` 1.0.4443.33 and `plotly.js-dist-min`. Then `bash try/run.sh closed all all`, one run at a time, because two of them would share the ports.
