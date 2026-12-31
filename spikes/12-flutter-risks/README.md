# What could still go wrong with Flutter

Written on 31 December 2026, before anything ran. The owner chose Flutter for the app, and a core that works with any launcher (D64). This tries the parts that are most likely to fail, before the board is written again. The code is throwaway, except the copies of the terminal and the editor, which can be the start of our own.

1. **Another launcher.** A program in Python, with nothing but its standard library, opens the café, runs it, shows live how far it is, and ends with the right rows and the picture of the chart. The core is not changed for it. Each thing that it has to know and that is written down nowhere is listed.
2. **Our own copies.** The terminal and the editor work as copies in our code. Only packages that Flutter itself brings are left besides. SQL, Python and shell code get their colours from our own code.
3. **The terminal** gets every letter right at 25, 60 and 120 ms between two letters, on Windows and Linux, and é and ü. `vim`, `less`, colours, `Ctrl+C` and 10,000 lines still work on Linux.
4. **The editor** has 95 of 100 letters on the screen within 33 ms in a file of 5,000 lines, on Windows.
5. **Chinese and Japanese.** Text that a system puts together step by step arrives once and complete, in the editor and the terminal, when Flutter is told the same as by a real input program. A person tries a real one later.
6. **A screen reader** is told the name, the grade and the state of each card, the buttons and the tabs, read with the tools of Windows that screen readers use.
7. **A view of ours** is drawn from its file: its title, a value, a chart and a table show the same words and numbers as on the board of today.
8. **A chart with 100,000 points** moves and zooms on Windows with 95 of 100 frames at most 2 ms later than an empty Flutter window measured right before. The point under the mouse is named, and it is the right one.
9. **The closed viewer** shows a page of Plotly on Windows, and pointing at it and zooming in it work. The page tries to reach a server of the test with a picture, `fetch`, a web socket, a form, a new window and a hint to connect. The server hears nothing. The page cannot read a file or the key of the board.
10. **Licences.** A check reads the licence of every Dart package, passes for ours, and fails for a made-up one under the GPL.

Marks 7 and 8 use charts of our own in Dart. A mark that needs a graphics card counts on Windows only. The rest of the test, on the Linux laptop of the owner, comes after it.

Not tested here: a Mac, phones, a real input program for Chinese or Japanese, and a real screen reader.

## What came out

Written on 31 December 2026, after all of it ran. The marks above are as they were before the first run. Each part tells more: [the closed viewer](viewer/RESULT.md), [charts](charts/RESULT.md), [the whole app on Windows](windows/RESULT.md) and [speed](speed/RESULT.md).

| Mark | Result |
| --- | --- |
| 1. Another launcher | **Passes**, twice. The second time it used the door as it is written down in `docs/DOOR.md`, and ran the café from the start to the end |
| 2. Our own copies | **Passes in the app.** It has no package besides Flutter, and its editor, terminal and colours for SQL, Python and shell code are our own |
| 3. The terminal | **Failed at first on Windows, passes after a repair.** A letter typed half a second after the last one could send the whole line again |
| 4. The editor | **Passes:** 95 of 100 letters are drawn within 13.7 ms, and within 22.9 ms on a screen with 60 pictures a second. The way from there to the screen is not in it |
| 5. Chinese and Japanese | **One case failed in the trial's editor. In the app all 32 pass**, with input programs that are imitated |
| 6. A screen reader | **Failed at first, passes after repairs.** The words inside the terminal are not told |
| 7. A view of ours | **Passes** |
| 8. A chart with 100,000 points | **The chart of the trial failed:** it held in 3 of 5 runs. **The one in the app passes** in 5 of 5. The right point is named in both |
| 9. The closed viewer | **Passes** since it runs in a box of Windows without a network (AppContainer). Before, two of its walls were switches that Microsoft does not promise to keep |
| 10. Licences | **Passes.** The check looks at Flutter's own parts too |

What is still weak:

- **Boards with 300 cards** had single frames of up to 26 ms where 7 ms would be right. After the repairs, the last run on a quiet computer had none above 6.7 ms. Zooming, moving and dragging are as smooth as an empty window. Only the moment when a zoom ends or a card is let go is up to 6.7 ms later than that.
- **10,000 lines at once** in the terminal have one frame of up to 11.5 ms, and of 8.2 ms on a quiet computer.
- **The browser that Windows has crashes one of its own helpers** in the box of the viewer. It is the one that reports crashes. Nobody sees it and the page works, but the box cannot allow it. The owner decides about that before the viewer ships.
- **Pages with scripts** worked in the test. In the app scripts stay off until the owner decides.

A Mac of GitHub built the app, passed its tests and opened a project. Nobody used it there.

Not tested: phones, Linux with a graphics card, a real input program for Chinese or Japanese, Narrator or NVDA itself, Windows 10, and a computer without WebView2.
