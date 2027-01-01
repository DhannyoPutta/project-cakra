# The app

Cakrawala in a window of its own, in Flutter, for Linux, Windows and the Mac. It is one launcher of the core (`../docs/DOOR.md`). The core counts, grades and reads files, and gives all figures and words. The app asks, draws, and says what somebody clicked.

```
just app examples/cafe    # build it and open a project
just app-check            # look for mistakes, run its tests, check all licences
just app-windows          # build it on Windows, from WSL
bash app/tool/speed/windows.sh    # measure how fast it is on Windows, off the screen
```

It needs the Flutter version that stands in `pubspec.yaml`, and no other.

## Where things go

| Folder | What |
|---|---|
| `lib/main.dart`, `board.dart`, `desk.dart`, `drawn.dart` | The window, the screen of one project, what its parts know about each other, and what a step has drawn. |
| `lib/core/` | The door: starting the core, asking it, hearing what changes. |
| `lib/look/`, `lib/parts/`, `lib/knobs/`, `lib/equations/` | Colours and sizes, controls, settings, equations. They know nothing about projects. |
| `lib/parts/chart/`, `lib/charts/`, `lib/views/` | Ready-made charts, chart cards on the canvas, and the cards of views. |
| `lib/canvas/`, `lib/panel/`, `lib/code/`, `lib/story/`, `lib/history/`, `lib/proposals/`, `lib/scratch/`, `lib/terminal/` | One part of the board each. |
| `lib/closer/` | Looking closer (D72): one `Lens` for each shape of data, such as the wall or the tree. `lenses.dart` says which one a file gets, and `around.dart` has what all of them share. |
| `lib/giving/` | The two signs at a result that copy and save it, and the same behind the right mouse button. |
| `lib/pictures/` | Reads SVG. Nothing in one can run or reach the network. |
| `lib/xterm/`, `lib/editor/` | Our copies of a terminal and an editor, each with its licence. They are ours to change. |
| `lib/system/`, `linux/`, `windows/`, `macos/` | Dialogs, the browser, the clipboard, windows. No system draws a bar above ours (`own_frame.dart`, and `frame` in each runner). |
| `lib/settings/` | The settings of the user, for all projects. They go through the input of the core and not through the door. |
| `lib/start/` | What shows while no project is open, and the small window for a new one. |
| `lib/tabs/` | The row on top: the tabs, the logo, and the buttons of the window (`window_row.dart`). |
| `tool/` | Checks the licences, and measures how smoothly a chart with very many points moves. |
| `viewer/` | The closed viewer, which shows pages that a step made on Windows. |
| `tool/speed/` | A program of its own that types, moves and drags in our real board and measures it in a release build. It is never part of the app. |

What knows nothing of widgets stays that way: figures and words in one file, widgets in another.

## The base

| File | What |
|---|---|
| `lib/look/theme.dart` | `Fonts`, `Gaps`, `Heights`, `Shapes`, `Signs`. No sizes of your own where one of these fits. |
| `lib/look/wear.dart` | `Look.of(context)`: `.colours`, `.canvas`, `.tone('heavy')`, `.words(size:, weight:, colour:, isCode:, line:)`. Every text gets its style from `words`. No colours of your own. |
| `lib/look/mixing.dart`, `path.dart` | `mix`, `contrast`, `readColour`. `pathOf` reads an SVG `d`, `dashed` cuts a path. |
| `lib/core/door.dart` | `Json`, `Refusal`, `wordsOf(error)`, `Signal`. |
| `lib/core/server.dart`, `here.dart` | `Server`: every call about the project of one tab. A widget gets it with `Here.of(context)`. `Load<T>` shows what comes from there. |
| `lib/state.dart` | What the core says, as types, and the words for it. |
| `lib/names.dart`, `lib/named.dart` | `coded`, `listed`. `Named('… `x` …')` shows names as names. |
| `lib/canvas/grid.dart`, `cards.dart` | The grid and the sizes of cards. |
| `lib/places.dart`, `colouring.dart` | Where the cards are, and which wires have a colour. Both show at once and tell the core afterwards. |
| `lib/parts/` | All controls: `Popup`, `Menu`, `Tabs`, `Bar`, `Message`, `Question`, `Toasts`, fields, `Tag`, `Section`, `Swatches`. `Panel` (`panel.dart`) is only the ground with round corners. |
| `lib/parts/window.dart` | `WindowAbove`: a window above everything else, such as the settings. |
| `lib/core/teller.dart` | `Teller`: state that several widgets share, and that tells them when it changed. |
| `lib/giving/` | `Give`: how something is copied and saved. `GiveButtons` shows it, `giveOf` knows it for each kind of result, `giveCard` for a chart, `givePicture` for any other picture. `GiveMenu` around a picture is its menu. |
| `lib/parts/finding.dart` | `Finding`: the search with Ctrl and F, around everything that belongs together. Whatever has words in it and is not `Printed`, `CodeEditor`, a story or the terminal becomes `Searched`, and is found too. |
| `lib/parts/press.dart`, `button.dart`, `hint.dart` | `Press` is under everything that is pressed: pointer, keyboard, ring, screen reader. `Button`, `SignButton`, `Shape`, `Working`, `Buttons`, `Hint`. |

## Rules

- Only `flutter` and `flutter_test`. No `material` or `cupertino`, no other package. A new one needs the yes of the owner.
- What comes from the core as JSON is an extension type over the map: `extension type Step(Json json)`. Fields in snake_case become getters in camelCase. A changed copy is `Step({...step.json, 'old': null})`. A list getter makes its list each time, so take it once into a variable.
- A small value without a life of its own is a record with a `typedef`. It is equal by its fields. Anything with many optional fields is a class.
- A union of words (`"open" | "folded"`) stays a `String`, with the words in its comment.
- State that lives in a widget is a `StatefulWidget`. State that several widgets share is a `ChangeNotifier` that is given to them. No packages for it.
- `Math.round` in JavaScript rounds .5 up, Dart away from 0. Use `(x + 0.5).floor()`. `sort` in Dart does not keep the order of equals. `Number("")` is 0.
- Texts and values from a project are plain text and nothing else. They never become markup or code.
- Everything that is pressed can be reached with the keyboard and has words for a screen reader. Colour never says something alone.
- The window can be taken only where a `Grip` lies (`lib/system/own_frame.dart`). Whoever adds something to the row on top puts it beside one and never over it. The system does the rest there: moving, a double click, the menu of the window.
- Clean up: every controller, node, timer, signal and subscription ends in `dispose`. After an `await` in a widget, check `mounted`.
- Speed: a frame has 7 ms. What moves often paints itself (`CustomPainter` with a `repaint` listenable) and does not build widgets. Long lists build only what shows.
- Write as the rest of the code: short names in plain words, booleans as `isOpen`, comments only for what the code does not say, in short simple sentences. Lines up to 160 letters. Do not run `dart format`.

## Trying it

`show(tester, widget, size:, theme:)` in a test puts a widget into a window with the real letters. `see(tester, 'name')` saves a picture of it into the folder that `SEE` names (`test/see.dart`). `test/cafe.dart` has the café example, and `test/whole.dart` a whole board with a made-up core. Look at the pictures, dark and light.
