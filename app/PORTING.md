# Porting the page to the app

The page of today (`crates/cli/page`) is the drawing for every screen (D64). The app looks, reads and behaves the same, with the same words. Where it can not, or should not, say so in your report. This file goes away when the port is done.

## Where things go

- `crates/cli/page/src/panel/areas.ts` becomes `app/lib/panel/areas.dart`: the same folder, the name in snake_case. Two files that belong together may become one.
- What knows nothing of widgets stays that way: figures and words in one file, widgets in another. The core gives all figures. A launcher asks and draws.
- Unit tests of the page (`tests/x.test.ts`) come along with what they test (`test/x_test.dart`, or in the folder of the part). Keep every case. Browser tests become widget tests: port what they check, and leave what only a browser can get wrong.
- Before you write a helper, look whether the base has it. Something that two parts need goes into the more basic one.

## The base

| File | What |
|---|---|
| `lib/look/theme.dart` | `Fonts`, `Gaps`, `Heights`, `Shapes`, `Signs`. No sizes of your own where one of these fits. |
| `lib/look/wear.dart` | `Look.of(context)`: `.colours`, `.canvas`, `.tone('heavy')`, `.words(size:, weight:, colour:, isCode:, line:)`. Every text gets its style from `words`. No colours of your own. |
| `lib/look/mixing.dart`, `path.dart` | `mix`, `contrast`, `readColour`. `pathOf` reads an SVG `d`, `dashed` cuts a path. |
| `lib/core/door.dart` | `Json`, `Refusal`, `wordsOf(error)`, `Signal` (what `AbortSignal` was). |
| `lib/core/server.dart`, `here.dart` | `Server`: every call about the project of one tab. A widget gets it with `Here.of(context)`. `Load<T>` is `useLoad`. |
| `lib/state.dart` | What the core says, as types, and the words for it. `Project` is `State` in the page. |
| `lib/names.dart`, `lib/named.dart` | `coded`, `listed`. `Named('… `x` …')` shows names as names. |
| `lib/canvas/grid.dart`, `cards.dart` | The grid and the sizes of cards. |
| `lib/parts/` | All controls: `Popup`, `Menu`, `Tabs`, `Bar`, `Message`, `Question`, `Toasts`, fields, `Tag`, `Section`, `Swatches`. `Panel` (`panel.dart`) is only the ground with round corners. |
| `lib/core/teller.dart` | `Teller`: what a React hook with state was. |
| `lib/parts/press.dart`, `button.dart`, `hint.dart` | `Press` is under everything that is pressed: pointer, keyboard, ring, screen reader. `Button`, `SignButton`, `Shape`, `Working`, `Buttons`, `Hint`. |

## Rules

- Only `flutter` and `flutter_test`. No `material` or `cupertino`, no other package. If something needs one, stop and report.
- What comes from the core as JSON is an extension type over the map: `extension type Step(Json json)`. Fields in snake_case become getters in camelCase. A changed copy is `Step({...step.json, 'old': null})`. A list getter makes its list each time, so take it once into a variable.
- A small value without a life of its own is a record with a `typedef`. It is equal by its fields. Anything with many optional fields is a class.
- A union of words (`"open" | "folded"`) stays a `String`, with the words in its comment.
- State that lives in a widget is a `StatefulWidget`. State that several widgets share is a `ChangeNotifier` that is given to them. No packages for it.
- `Math.round` in JavaScript rounds .5 up, Dart away from 0. Use `(x + 0.5).floor()`. `sort` in Dart does not keep the order of equals. `Number("")` is 0.
- Texts and values from a project are plain text and nothing else. They never become markup or code.
- Everything that is pressed can be reached with the keyboard and has words for a screen reader. Colour never says something alone.
- Clean up: every controller, node, timer, signal and subscription ends in `dispose`. After an `await` in a widget, check `mounted`.
- Speed: a frame has 7 ms. What moves often paints itself (`CustomPainter` with a `repaint` listenable) and does not build widgets. Long lists build only what shows.
- Write as the rest of the code: short names in plain words, booleans as `isOpen`, comments only for what the code does not say, in short simple sentences. Lines up to 160 letters. Do not run `dart format`.
- Flutter's `State` and `Card` are not in the way: nobody imports `material`, and the state of the project is `Project`.

## Trying it

`AT=/your/worktree/app bash /tmp/s31/flutter/tools/fl.sh COMMAND`, for example `dart analyze lib test` (no issues, no warnings) or `bash -c 'SEE=/tmp/s31/see/you flutter test test/parts'`. `SEE` is where pictures go. In a test, `show(tester, widget, size:, theme:)` puts a widget into a window with the real letters, and `see(tester, 'name')` saves a picture of it (`test/see.dart`). `test/cafe.dart` has the café example.

Look at your pictures, in the dark and in the light theme, next to the page. `node tests/browser/gallery.ts` and the browser tests show how the page can be opened with Chrome (`/opt/google/chrome/chrome`). Its `node_modules` is in `/tmp/s31/board/crates/cli/page`; link it, do not install.

Test only what you touched while you work, and all of it at the end. The computer is shared: at most one heavy command of yours at a time, each under two minutes.
