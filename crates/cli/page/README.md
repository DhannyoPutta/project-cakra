# The page of the board

What `cakrawala board` shows in the browser. The server behind it is in [`../src/board`](../src/board).

- `src/theme.ts` has every colour, font, shape and icon. Nothing else may, and a test checks that.
- `src/react.ts` is the only file that knows React.
- `src/canvas/` is the board. `grid.ts`, `view.ts`, `wheel.ts` and `cards.ts` only calculate and know nothing of the page.
- `try/` is a page with made-up cards, only for trying and testing.

Needs Node 24 or later. First `npm ci`, then:

| | |
|---|---|
| `npm run try` | Shows made-up cards. `?cards=200` in the address says how many |
| `npm run check` | Checks the types |
| `npm test` | Tests the calculations and the rules, without a browser |
| `npm run test:browser` | Tests with a real mouse, wheel and keyboard in Chrome, and in Firefox if `FIREFOX` names it. `CHROME` can name another browser, such as Edge |
| `npm run speed` | Measures how evenly 200 cards move |

`PAGE` names a page that is served already, for a browser on another system.

## Speed

Target: with 200 cards, 95 of 100 frames under 20 ms and none over 50 ms, while a card is dragged and while the board is moved or zoomed. The browser sorts in every frame whatever is clipped, scaled, moved by itself, or listens to the wheel or touch. So cards do as little of that as possible, and a pane of glass over the board listens for all of them.
