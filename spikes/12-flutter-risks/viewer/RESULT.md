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

## Error windows on the screen of the user

31 December 2026, while the tests ran. Windows showed "msedgewebview2.exe - Application Error, Breakpoint 0x80000003" 28 times between 02:54 and 05:18. **A user of the app would have seen one for each page.** The tests did not notice, because none of them looked for crashes.

- **What stops:** the crash reporter of the browser (`--type=crashpad-handler`), within about a second of its start. Not the page, not the browser, and not because something was killed. In the last run there were five windows for five pages.
- **Why:** both memory dumps that Windows kept (of the processes 10928 and 30184, WebView2 159.0.4402.78) have this line in them:

  ```
  [1231/051109.128:FATAL:third_party\crashpad\crashpad\util\win\exception_handler_server.cc:321] Check failed: . CreateNamedPipe: Access is denied. (0x5)
  ```

  The browser makes a pipe that the system, the user and "all app packages" (`S-1-15-2-1`) may open, and its crash reporter opens it a second time. The strict box gives up exactly that group.
- **The cause cannot be repaired here.** The rights of the pipe are fixed in the browser, and we found no switch that turns the reporter off. `IsCustomCrashReportingEnabled` only stops the sending. The ordinary kind of box would let it start, but it also opens what every app from the store may read.
- **What was changed:** `Inside` tells Windows to show no error windows (`SetErrorMode`), and the programs started from there inherit it. The crash reporter still ends in the same way, but nobody sees it. The page does not need it.
- **Decided for the test build:** the strict box stays, and the silent crash of the reporter is accepted. The owner decides before the viewer ships.

**Zero events in the log do not prove a repair.** The reporter crashes as before, and Windows is only told to say nothing, so the log is empty whether it is repaired or not. The same silence would hide a crash of the page or of the browser. Node does it to its children too, so the empty log of the earlier rounds says nothing either. The tests therefore look at the programs themselves:

| | What the tests do |
| --- | --- |
| The crash reporter ends with `80000003` | known: counted, and told next to the number of pages |
| It does not, in the strict box | told, because then perhaps no crash is seen at all |
| Any other crash in the box: page, browser, or one that nobody could watch | the test fails |
| Any crash in the event log | the test fails, because the user saw a window |

The rounds count in the box (`viewer_try.exe`, `crashes.mjs`). In the real app nobody counts there, so the test holds on to the programs of the page from outside and reads how they ended. It does not see the crash reporter, which is gone too fast.

**Tried after the change**, 31 December 2026, 06:00 to 06:13: no error window, no event 1000, no popup and no new memory dump, in the real app and in all rounds. In the box the counter saw what was expected: the crash reporter crashed 18 times for 18 pages in the strict box, and not once for 18 pages without a box. So the box is the cause, and the silence works.

It also found two crashes that nobody had seen before:

- `many`, a table of 1.5 million rows: the program of the page runs out of stack (`c00000fd`) after 9 s, and the viewer ends with it. For that the app has the words "The page has stopped." This page was not opened in the real app.
- **A page with scripts that uses WebRTC crashes the graphics program of the browser** (`gpu-process 80000003`), 7 of 7 times with only the box, and also once each with the rules, the switches and the request filter. The page still shows, and nothing was heard. With the script that removes WebRTC it does not happen. Scripts are off in the app, so no page gets there. Why it crashes was not looked for.

## A page that never comes

`deep` has 200,000 boxes inside of each other. It did not crash: the program of the page counts and counts. Tried on Linux with Chrome 156, not with WebView2:

| Page | Ready after |
| --- | --- |
| 100,000 `<div>` inside of each other | 1.3 s |
| 130,000, 160,000 and 200,000 | not after 45 s, with the processor busy and 230 MB |
| 200,000 `<div>` beside each other | 2.1 s |
| 200,000 `<span>` inside of each other | 5.7 s |

Where in the browser the time goes was not looked for. In the app, the user sees the turning sign for 25 s. Then the page is ended, and the place says "This page took too long to open, so it was stopped. It may be too large, or its script never ends.", with the buttons to show it again and to open it in the browser. Before, it said only that the page could not be shown.

## What stays

- The crash reporter of the browser crashes for each page, see above.
- A page that broke out shares the keyboard queue with the app, as every window inside of another does. It could take the keyboard, or hang and hold up the app.
- Two cards that lie over each other: the page is always on top.
- A page that takes longer than 25 s is given up. 200,000 elements inside of each other and a table of 1.5 million rows were.

## Tried again with the last program

With the silence about the crash reporter, at low priority and off the screen, while a program of the owner was open beside it.

| | Result |
| --- | --- |
| 18 pages without scripts, only the box, and all walls | nothing heard, 18 of 18 shown |
| 2 pages with scripts, only the box, and all walls | nothing heard. With only the box the graphics program crashed, see above |
| The same without walls | 5 of 18 and 2 of 2 heard, so the server does hear |
| `probe.exe` in the box | as in the table above: no network, no names, no files of the user, no memory of the app. It still reads the registry, takes a picture of the screen and starts a program in its box |
| Pages that want too much | five show and end cleanly, also an empty one and one that is no HTML. `deep` did not show in 15 s, `many` crashed after 9 s, see above |
| Libraries only from Windows | `viewer.exe` has it in its header (`0x800`), read from an earlier build |

In the real app, once with a hand for tests (`whole.dart`) and once with the program that people get:

| | Result |
| --- | --- |
| Page of a step | shows 2.3 to 3.1 s after the start, and after 8 s in the first start of all |
| Size of the window | the page follows, and is cut at the edge of its panel |
| Scrolling | the page follows. Only tried with the hand |
| A menu over the page | the page hides, and comes back |
| A menu beside it | the page stays |
| Another tab, and back | the viewer ends, and a new one starts |
| Closed, and killed, with the page open | 0 processes and 0 boxes after 0.4 to 0.5 s |
| Everything killed at once | one box stays, and the next start takes it away. No name stays in the registry |
| Our window in front | never |

The keyboard was not tried again after the silence. Before it, it went in, through and out, and a click brought it into the page.

## Not tested

- How it looks on a screen, a real mouse and keyboard, other scaling than 100 %, a computer without WebView2, Windows 10, and a page that really breaks out.
- A later version of the browser. Its crash reporter may change, and the tests say so if it does not crash any more.

## Again

`bash app/viewer/try/build.sh`, then `bash app/viewer/try/walls.sh NAME WALLS KIND`, for example `box-only box still`. In the real window: `bash app/viewer/try/app.sh build` and `app.sh try`, also with `-Kill`. In the whole app: `app.sh build whole`, `app.sh copy FOLDER`, `app.sh page -Hand` and then `app.sh page`. Put `bash app/viewer/try/guard.sh` in front of each, so that it does not run while somebody plays, and stops if an error window comes up. After a change, `app.sh page -One` first: one page, and then the event log. `node --test app/viewer/try/crashes.test.mjs` runs anywhere. What a broken run left: `bash app/viewer/try/tidy.sh`.
