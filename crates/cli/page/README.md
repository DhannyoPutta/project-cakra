# The page of the board

What `cakrawala board` shows in the browser. The server behind it is in [`../src/board`](../src/board).

- `src/theme.ts` has every colour, font, shape and icon. Nothing else may, and a test checks that.
- `src/react.ts` is the only file that knows React.
- `src/server.ts` is the only file that talks to the program. `src/state.ts` turns what it says into cards and wires.
- `src/runs.ts` starts, stops and allows, and knows which question is open. `src/Question.tsx` shows it. A yes counts only for the text that was on the screen, and the server checks that again.
- `src/panel/` is the lower part, with the result, the code, the output and why.
- `src/code/` is the editor for the code of a step. `codemirror.ts` is the only file that knows CodeMirror, and `edit.ts` decides when to save and what to do if somebody else changed the file.
- `src/change.ts` sends changes of steps and wires. The program writes them into the project file, and the page then shows what that file says.
- `src/terminal/` is the terminal in the panel. `xterm.ts` is the only file that knows xterm.js, and `shell.ts` only calculates.
- `src/tabs/` is the row of open projects. `src/at.ts` gives each part of the page the project that it belongs to.
- `src/canvas/` is the board. `grid.ts`, `view.ts`, `wheel.ts`, `cards.ts`, `tidy.ts`, `layout.ts` (cards moved by hand) and `detour.ts` (wires around cards) only calculate and know nothing of the page.
- `dist/` is the finished page, as one file, and the rule for which script and styles it may use. It is committed, and the program contains it. After a change run `just page`. `just check` says if that was forgotten.
- `try/` is a page with made-up cards, only for trying and testing.

Needs Node 24 or later. First `npm ci`, then:

| | |
|---|---|
| `npm run try` | Shows made-up cards. `?cards=200` in the address says how many |
| `npm run check` | Checks the types |
| `npm test` | Tests the calculations and the rules, without a browser |
| `npm run test:browser` | Tests with a real mouse, wheel and keyboard in Chrome, and in Firefox if `FIREFOX` names it. `CHROME` can name another browser, such as Edge |
| `npm run speed` | Measures how evenly 200 cards move |

`PAGE` names a page of `try/` that is served already, and `BOARD_SMALL`, `BOARD_ASKING`, `BOARD_HEAVY`, `BOARD_EDIT`, `BOARD_BUILD` and `BOARD_TERMINAL` boards of the test projects (`tests/browser/project.ts`), for a browser on another system.

Texts from a project are always shown as text and never as HTML.

## Speed

Target: with 200 cards, 95 of 100 frames under 20 ms and none over 50 ms, while a card is dragged and while the board is moved or zoomed. The browser sorts in every frame whatever is clipped, scaled, moved by itself, or listens to the wheel or touch. So cards do as little of that as possible, and a pane of glass over the board listens for all of them.
