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

# For the app: the viewer in a box of Windows

31 December 2026, `app/viewer` and `app/lib/viewer`. This closes the weak point above: **the box alone holds, without a single switch of the browser.**

The viewer is a program of its own beside the app. One half runs with the rights of the user, holds the place in the window and clears up. The other half has WebView2 in it and runs in an AppContainer of the strict kind (LPAC), a new one for each page. WebView2 needs two rights to start there, `lpacCom` and `registryRead`. Neither is about the network or files, and no administrator is needed. Windows itself said that all 7 processes are in the box.

## What the server heard

| Pages | No walls | Only the box | All walls |
| --- | --- | --- | --- |
| 18 without scripts, 17 of them with a trick | 5 were heard | nothing | nothing |
| 2 with scripts turned on for the test | both were heard | nothing | nothing |

The other 12 tricks without scripts did not work in an open viewer either, so their silence says little. Scripts are off in the app (`kScripts` in `app/viewer/viewer.h`).

A program of our own stood in for a page that broke out of the browser:

| What it tried | No box | Strict box |
| --- | --- | --- |
| TCP and UDP to this computer, the local network and the internet, a request with WinHTTP | worked | no, it cannot even make a socket |
| Finding a name (DNS), also through the service of Windows | worked | no |
| The user's folder, documents, program data, a new file there | worked | no |
| Reading the memory of the app | worked | no |
| Messages to the other half | worked | no |
| Reading the user's environment and programs in the registry | worked | **worked** |
| Taking a picture of the screen | worked | **worked** |
| Starting another program | worked | worked, in the same box |

So such a page could see something, but found no way to send it anywhere.

## Asked for by the review

| | Result in the box |
| --- | --- |
| Network, DNS, files of the user | closed, see above |
| New windows | refused. With no walls, `target="_blank"` and `window.open` opened none, and only the `ping` of the link was heard |
| Downloads | refused, no file came |
| Clipboard | **not tested**, because it is the clipboard of the user. A page without scripts has no way to it. A page that broke out may have one |
| Keyboard | Tab goes in and out, Escape leaves, a click brings it into the page. `autofocus` does not take it |

New windows, downloads, permissions and other programs are refused by the viewer in every run, also in the ones without walls. So the box was not tested alone for them.

## In the real window

Off screen, and Windows was asked where everything is: the page follows place, size and scrolling, is cut where its surroundings end, and hides. It hides by itself when something with an `Over` around it covers it. After a normal end and after killing the app, no process and no box was left.

**Costs:** the page shows after 2.3 to 3.1 s, and after 1.4 s without a box. The strict box is no slower than the other kind. 160 MB in 7 to 9 processes while a page shows. `viewer.exe` has 0.4 MB.

## What stays

- A page that broke out shares the keyboard queue with the app, as every window inside of another does. It could take the keyboard, or hang and hold up the app.
- Two cards that lie over each other: the page is always on top.
- A page that takes longer than 25 s is given up. 200,000 elements inside of each other and a table of 1.5 million rows were.

## Not tested

- The last changes were made while Windows was in use: `Over` in the real app, the call at the start, and loading libraries only from Windows (`/DEPENDENTLOADFLAG`). They are tested on Linux or only written.
- With the last program, only 9 of the 18 pages were tried again. The full rounds were run before the keyboard and the end were repaired.
- How it looks on a screen, a real mouse and keyboard, other scaling than 100 %, a computer without WebView2, Windows 10, and a page that really breaks out.

## Again

`bash app/viewer/try/build.sh`, then `bash app/viewer/try/walls.sh NAME WALLS KIND`, for example `box-only box still`. In the real window: `bash app/viewer/try/app.sh build` and `app.sh try`, also with `-Kill`. What a broken run left: `bash app/viewer/try/tidy.sh`.
