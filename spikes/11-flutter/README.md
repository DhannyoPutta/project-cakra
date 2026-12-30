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
