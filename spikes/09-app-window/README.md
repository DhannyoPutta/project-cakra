# The board in a window of its own

Written on 30 December 2026, before anything ran. Asked for by the owner: a native app with an executable, and no Electron. A web view inside the app is fine.

The trial is a small Rust program with [wry](https://github.com/tauri-apps/wry) 0.58.3. It opens a window, and the web view of the system shows the page of the board that we already have: WebView2 on Windows, WebKitGTK on Linux. It starts `cakrawala board --no-open` and reads the address from it. The code is throwaway.

The app passes on a system if all of these hold there:

1. **The café project** opens in the window, runs whole, and shows its charts.
2. **The page tests** that Edge and Chrome pass, 250 of them, pass in the window too, with real mouse and keyboard input. If one fails, it passes only after a repair in the page or in the app, or if the same thing works by hand and the fault is that of the test tool.
3. **200 cards** move as smoothly as in the browser: in each measurement of `npm run speed`, 95 of 100 frames take at most 2 ms more than in Edge (Windows) or Chrome (Linux) on the same computer, measured right before or after.
4. **By hand:** typing in the editor, copying and pasting between the app and another program, the terminal, saving a chart as a file, and a link of a story, which has to open in the real browser.
5. **Closing the window leaves nothing running**, also while a step runs: 10 seconds later there is no process of the app, the board, the step or the web view.
6. **It stays closed to others:** the key of the board is in no command line, the window shows no address but that of the board, and the page has no way into the program except the server that it has already.
7. **The start:** the cards are there at most 3 seconds after the program starts, the second time it is opened. The program adds at most 10 MB.

If only Linux misses, Linux keeps the browser for now and Windows gets the app.

Not tested here: a Mac, a computer with Linux and no Windows, and an NVIDIA card under real Linux, where [blank windows](https://v2.tauri.app/develop/debug/linux-graphics/) are known.

## Result

Run on 30 December 2026. **Windows passes, Linux does not yet.** As written above, Linux keeps the browser for now.

| | Windows (WebView2) | Linux (WebKitGTK 2.52.6, in a container, drawn without a graphics card) |
|---|---|---|
| 1. The café | yes | yes |
| 2. Page tests | **250 of 250** | **missed**: 268 of 279 (29 of them are of the canvas and the parts alone, which were not run on Windows). See below |
| 3. 200 cards | the same as Edge: half of the frames 5.6 ms, 95 of 100 within 5.7 ms | **missed**: 95 of 100 within 34 ms when zooming and stops of up to 0.8 s. Chrome there: 16.8 ms |
| 4. By hand | saving a chart and a link outside work. Typing and the terminal only in the page tests. **The clipboard with another program was not tried**, to leave that of the owner alone | typing, pasting from another program, the terminal, saving and a link outside work, with the mouse and keyboard of a screen in the container |
| 5. Closing | nothing left, after 0.3 s, also while a step runs | nothing left, after 0.1 s, also while a step runs |
| 6. Closed to others | the key is in no command line, another address does not open in the window | the key is in no command line. The other address was not tried |
| 7. The start | cards after 0.8 to 1.0 s, the first time 3.2 s. The program has 1.0 MB | page after 0.9 to 1.1 s. The program has 1.3 MB |

On Windows, 7 was with a development build of the board.

What the trial taught:

- **WebKitGTK keeps a message of the server until the next one comes**, so the board could wait forever for its project. An empty message 20 ms later repairs it (`pushed` in `calls.rs` on this branch).
- **Two faults of our page show only in WebKit**, so probably in Safari as well: a click into a field did not select all of it, and a drawing saved as SVG lost a letter where a line wraps. Both are repaired on this branch and still need tests of their own.
- Of the 11 tests that Linux missed, one passed when it ran alone, and two are about the wheel, which works with a real mouse. The others are not explained yet.
- **If the app is killed by force, the board goes on**, because it is a second program here. The real app has to be one program.
- The guard for addresses has to let `blob:` through, or WebKitGTK saves no files.

Not tested: a Mac, Linux on a computer of its own, a real NVIDIA driver under Linux, two screens with different scaling, and pinching on a touchpad.
