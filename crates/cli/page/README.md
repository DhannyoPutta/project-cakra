# The page of the board

What `cakrawala board` shows in the browser. The server behind it is in [`../src/board`](../src/board).

- `src/theme.ts` has every colour, font, shape and icon. Nothing else may, and a test checks that.
- `src/react.ts` is the only file that knows React.
- `src/server.ts` is the only file that talks to the program. `src/state.ts` turns what it says into cards and wires.
- `src/runs.ts` starts, stops and allows, and knows which question is open. `src/Asking.tsx` shows it. A yes counts only for the text that was on the screen, and the server checks that again.
- `src/panel/` is what stands next to the cards. `Areas.tsx` puts the areas on the page, `Panel.tsx` is one of them, with the result, the code, the output and why. `areas.ts` only calculates where each tab is and goes.
- `src/code/` is the editor for the code of a step. `codemirror.ts` is the only file that knows CodeMirror, and `edit.ts` decides when to save and what to do if somebody else changed the file.
- `src/change.ts` sends changes of steps and wires. The program writes them into the project file, and the page then shows what that file says.
- `src/scratch/` is the scratchpad. `tries.ts` only calculates and sends what is typed, `useTries.ts` knows what somebody can do with a try, and `Scratchpad.tsx` shows them.
- `src/views/` is the tab with the views, which are files in `views/` of the project. `views.ts` and `layers.ts` only calculate, `ViewCard.tsx` is one card, and `CardForm.tsx` makes and changes one.
- `src/story/` is the story of a step. `read.ts`, `draw.ts` and `write.ts` only calculate, `Insets.tsx` is what stands inside of the text, and `equations.ts` is the only file that knows KaTeX.
- `src/terminal/` is the terminal in its tab. `xterm.ts` is the only file that knows xterm.js, and `shell.ts` only calculates.
- `src/tabs/` is the row of open projects, and `sides.ts` says which two show if they stand next to each other. `src/hold.ts` follows the pointer whenever something is dragged there or between the areas. `src/at.ts` gives each part of the page the project that it belongs to.
- `src/parts/` is the library: buttons, fields, lists, ticks and switches, a calendar, menus, tabs, sections, messages, questions, labels, and the values of a step. Screens make none of their own, and give a part only its place and width (D52). `pick.ts` and `days.ts` only calculate. `pictures.ts` has a small picture of every chart, and `saving/` makes files of a card. `try/parts.html` shows every part with its states.
- `src/parts/chart/` draws every chart without any package. The program gives a figure in the units of the data (`figure.ts`), `plot.ts` works out where its marks stand (`scaled.ts` between two scales, with `bubbles.ts` and `hexagons.ts` for marks that have a size, `grid.ts` for cells, `lengths.ts` for lying bars, `pairs.ts` for small charts of each column against each other one, `trail.ts` below a large number, `falls.ts`, `ring.ts`, `tiles.ts`, `stages.ts`, `bands.ts` and `moves.ts` for one kind of mark each, `boxes.ts` for violins, candles and ranges, `forest.ts` for estimates with an overall one, `sankey.ts` for bands between places, `arrows.ts` for directions, `threads.ts` for rows over many scales, `joins.ts` for what is alike, `tree.ts` for the questions of a model, `network.ts` for links, `panels.ts` for small charts of each group, `below.ts` for the parts of a line in rows, `ranks.ts` for places, `fits.ts` for groups that fit or not, `swarms.ts` for points beside each other, `field.ts` for a spectrogram, `hills.ts` for a map with lines of the same height, and `calendar.ts`, `timeline.ts` and `ridges.ts` for what their names say), `sheet.ts` with `Sheet.tsx` makes a real table instead, `marked.ts` with `Marked.tsx` marks words of a text and places in an image, `measures.ts` draws lengths over one, `Pointing.tsx` answers the pointer in these three, `closer.ts` cuts a part out of it, `pointer.ts` finds the mark under the pointer and sleeps until one comes (D53), `legend.ts` knows by name what somebody left out, and `Figure.tsx` puts it on the page. `look.ts` puts the look that a card or a step wants on a figure (D54), so that every part gets it from one place, and `format.ts` writes numbers and days as somebody wants them. `tests/browser/gallery.ts` has an example of every part, and `tests/browser/looks.ts` one of every change of the look.
- `src/canvas/` is the board. `world.css` is what is drawn on it, measured by its grid. `grid.ts`, `view.ts`, `wheel.ts`, `cards.ts`, `tidy.ts`, `layout.ts` (cards moved by hand), `room.ts` (what an open card pushes down) and `detour.ts` (wires around cards) only calculate and know nothing of the page.
- `dist/` is the finished page, as one file, and the rule for which script and styles it may use. It is committed, and the program contains it. After a change run `just page`. `just check` says if that was forgotten.
- `try/` has a page with made-up cards, one with every part and one with twenty charts, only for trying and testing.

Needs Node 24 or later. First `npm ci`, then:

| | |
|---|---|
| `npm run try` | Shows made-up cards. `?cards=200` in the address says how many |
| `npm run check` | Checks the types |
| `npm test` | Tests the calculations and the rules, without a browser |
| `npm run test:browser` | Tests with a real mouse, wheel and keyboard in Chrome, and in Firefox if `FIREFOX` names it. `CHROME` can name another browser, such as Edge |
| `npm run speed` | Measures how evenly 200 cards move, and how fast charts answer the pointer |

`PAGE` names a page of `try/` that is served already, and `BOARD_SMALL`, `BOARD_ASKING`, `BOARD_HEAVY`, `BOARD_EDIT`, `BOARD_BUILD`, `BOARD_TRY`, `BOARD_VIEW` and `BOARD_TERMINAL` boards of the test projects (`tests/browser/project.ts`), for a browser on another system.

Texts from a project are always shown as text and never as HTML.

## Speed

Target: with 200 cards, 95 of 100 frames under 20 ms and none over 50 ms, while a card is dragged and while the board is moved or zoomed. The browser sorts in every frame whatever is clipped, scaled, moved by itself, or listens to the wheel or touch. So cards do as little of that as possible, and a pane of glass over the board listens for all of them.

Below half of the real size, cards show only a few large words (D61). `data-simple` on the canvas turns that on for all of them at once, and only when the zoom rests, because the browser then paints every card again.
