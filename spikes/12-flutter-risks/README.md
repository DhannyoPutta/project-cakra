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
