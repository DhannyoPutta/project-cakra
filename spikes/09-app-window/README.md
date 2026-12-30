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
