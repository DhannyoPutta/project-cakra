# The board in Flutter

Written on 30 December 2026, before anything ran. The owner wants the same feel on every system, has built apps with Flutter and likes how they feel. This trial runs next to one with Electron (`spikes/10-electron`, on the branch `spike/electron`).

With Flutter, the whole page would be written again in Dart, about 30,000 lines. So this trial does not ask whether the board can be rebuilt, but whether the parts that could stop it are good enough: the canvas, the code editor and the terminal. The engine and the server of the board stay as they are, and the app talks to that server. Flutter 3.50.4, its own renderer as it comes, `re_editor` 0.10.0 and `xterm` 4.0.0. The code is throwaway.

The trial passes on a system if all of these hold there:

1. **The café project** opens from the real server, runs whole while the cards follow it live, and shows its chart with the right numbers.
2. **200 cards with wires**, drawn as those of today, with the same movements as `npm run speed`: at rest, dragging a card, moving, zooming, and zooming past half of the real size.
   - Windows: 95 of 100 frames come at most 2 ms later than in Edge on the same computer.
   - Linux: Flutter draws at most 60 times a second there. 95 of 100 frames come within 18.7 ms, and none takes more than 50 ms.
3. **The editor** edits the code of a real step and saves it: colours for SQL and Python, selecting with the mouse and the keyboard, copying and pasting with another program, undo and redo, search, and letters made of two keys, such as é. In a file of 5,000 lines, 95 of 100 letters are on the screen within 33 ms.
4. **The terminal** runs the shell of the board: colours, a program that fills the whole screen (`vim` or `less`), another size of the window, `Ctrl+C`, copying and pasting, and 10,000 lines without losing one.
5. **The same feel:** the same code runs on Windows, Linux and in a browser, and pictures of the three next to today's board show the same colours, sizes and letters. Each difference that is seen is named.
6. **Closing the window leaves nothing running**, also while a step runs, 10 seconds later. The key of the board is in no command line.
7. **The start:** the cards are there at most 3 seconds after the program starts, the second time it is opened.

If the editor or the terminal misses something that only a change inside the package can repair, that counts as a miss, and the size of the repair is written down.

Only written down, without a mark: the size of the app, the memory with the café open, what a screen reader is told, and how many lines of Dart the trial needed for what it shows.

**In a browser only the 200 cards are tried**, because the server of the board answers no page but its own, and that check stays.

Not tested here: a Mac, phones, a computer with Linux and no Windows, and Linux with a screen faster than 60 Hz.

## Result, 30 December 2026

Flutter 3.50.4, `re_editor` 0.10.0, `xterm` 4.0.0. Windows 11 with an RTX 4060 and a screen of 180 Hz, the window off screen. Linux in a container with a hidden screen (Xvfb), where the processor does the drawing. **It passes on Windows except for the terminal, and misses three marks on Linux.**

| Mark | Windows | Linux |
| --- | --- | --- |
| 1. Café | passes | passes, same chart and numbers |
| 2. 200 cards | passes: 95 of 100 frames within 6.4 to 7.3 ms, Edge 5.6 ms (limit 7.6), two runs | **misses**: 26 to 31 ms (limit 18.7), slowest 38 ms |
| 3. Editor | passes in speed: 95 of 100 letters within 10.3 ms (limit 33). Copying and pasting were not tried, to leave the clipboard of the owner alone | everything works, but **misses** in speed: 55 ms |
| 4. Terminal | **misses**: no letter arrives until the package is repaired. `vim` and copying were not tried | **misses**: letters come double until the package is repaired. The rest works |
| 5. Same feel | same colours and sizes, own letters of the system | the same |
| 6. Closing | nothing left, also while a step runs. Key in no command line | the same |
| 7. Start | cards after 0.4 s | cards after 0.4 s |

**The terminal.** `xterm` had its last release in February 2024. Typed letters come double on Linux, also with 120 ms between two of them. On Windows, Flutter now wants to know the window of a text field, and the package does not say it. `xterm-letters.patch` repairs both with 19 new lines. With it, every letter was right at 25, 60 and 120 ms on Linux and at 25 and 120 ms on Windows. The other way of the package, only keys, works on Linux without a repair but loses é and ü. Whoever builds on this package has to look after it.

**Speed on Linux** says little about a real computer. The container has no screen that a graphics card can draw to. With the RTX 4060 lent through WSL, it was slower still (32 to 67 ms), because each picture has to be copied back. What stays true on every computer: Flutter draws at most 60 times a second on Linux (`vsync_waiter_fallback.cc`).

**Zooming** missed at first (up to 17 ms on Windows), because letters of a new size are made in each frame. Now each card is a picture while the zoom moves, and is drawn anew when it rests.

**In a browser** (Edge, WebAssembly) the 200 cards work: 95 of 100 frames within 6.4 to 7.2 ms, 11 to 12 ms while zooming, with one frame of 82 ms. The page loads 4.9 MB. The letters differ, because a browser gives Flutter none of the system's. Without letters of its own, the app would get them from Google, which does not fit a program that works offline.

**Differences to today's board:** letters are those of the system, and code looks a little bolder on Windows. Letters that come with the app would make all systems equal.

**Written down:** the app is 27 MB on Windows and 23 MB on Linux, without the program `cakrawala` itself. It uses 127 to 148 MB of memory with the café open, plus 45 MB for the board. The trial needed about 1,600 lines of Dart. Cards have a text for a screen reader, but none was tried.

**Not built:** settings, views, stories, chart cards, history, proposals, themes, drawing wires, and the list of mistakes in a project. The page of today has about 24,700 lines of TypeScript and styles without its tests, among them all charts. They would have to be written again in Dart.
