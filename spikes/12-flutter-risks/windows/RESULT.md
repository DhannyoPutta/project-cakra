# Mark 6 and the whole app on Windows

31 December 2026, Windows 11, Flutter 3.50.4, the finished folder of `just app-windows` from 9675f381 with the real core. The window stands away from the screen. `hand.ps1` reaches it with messages to its own window and reads it with UI Automation, which Narrator and NVDA use too.

## What has to be true

Written before the first run.

| | Passes if |
| --- | --- |
| 1. The café | Allow, run, live progress, results, a picture on its card, a new chart, a saved change in the code, a terminal with output, the story, views, history, a second project as a tab, light and dark: each works once and its picture shows no fault |
| 2. Hard endings | Closing and killing the app while a step runs leaves no program of ours after 5 seconds. A second start breaks nothing in the first. A folder with spaces and `é` opens, runs and saves |
| 3. Mark 6 | UI Automation gives the name, grade and state of every card, the name and kind of every button and tab, the text of the editor, and the question before a run with its answers |
| 4. Keyboard only | Open a project, choose a card, run, answer the question, change code, close, without one click |

## Where it stands

All four were tried. The second half ran on the same day, on goal/flutter ca54aab4, which has the new row at the top, with the repairs below. It was a trial build that takes its own picture (`app/test/pictured.dart`).

| | Result |
| --- | --- |
| 1. The café | **Passes.** Some looks are listed for the owner below |
| 2. Hard endings | **Passes.** One new fault came with a repair and was repaired: see "Read out" |
| 3. Mark 6 | **Failed at first, passes after repairs.** The words inside the terminal are not told, and Narrator itself was never heard |
| 4. Keyboard only | **Failed at first, passes after a repair.** The dialog of Windows that chooses a folder was answered by the test, not by keys |

One mistake of mine: from 06:33:02 to 06:34:49 a window of the app stood on the owner's screen, because a second start missed the setting that keeps it away. I ended that one program. It had added one line to the owner's own list of projects, and I took out that line only. `hand.ps1` now sets this before anything else.

## 1. The café

- The window is there after 0.9 seconds, and 0.3 seconds later the whole board can be read. The very first start of all was slower: after 5 seconds the picture was still white, with the right title. Whether that comes from Windows checking a new program is not known.
- "Run 4 steps" opens the question with the folder, both Python programs and the line about the missing sandbox. After "Allow" the cards go through "running", "packages", "needs forecast" and their results.
- All steps were done after 2 min 37 s. Of that, 94 seconds went to fetching the packages of `forecast` and 57 to those of `chart`. `forecast` itself took about 3 seconds and `chart` about 5. Three earlier runs were closed while they were still fetching, so some of it was there already.
- The picture of `chart` stands on its card and in the Result tab, and `shopping` shows 15.0.
- Beside a picture from Linux, taken before a run, the board looks the same: letters, places, colours, lines. Only the frame of the window differs. This was looked at by eye and at 100 % only.

### The second half

- A line chart was added. Code with an `é` was typed, saved and found on the disk. The steps after it said "daily changed", and `daily` ran by itself.
- The terminal opens PowerShell in the folder of the project, and `é ü ñ` are right. A `✓` that was echoed did not come out. Not looked into.
- The story was saved in `stories/daily.md`, a view "Week" was made, and the history shows 5 runs.
- A second project comes as a tab. The light scheme shows no fault.
- 125 % and 150 % are sharp and complete. There is one screen here, at 100 %, so a trial build was told another scaling. A real change of screen was not tried.

For the owner, not changed:

- The ring of the keyboard cuts into the letters of a tab ("Views"), and the ring of the button for the theme is cut off at its bottom.
- The title of the window says only "cafe" when two projects have that name.
- The second window of a double start stays open with one sentence in it.
- "We do not know how much Popen does:" ends with a colon in the row at the top.
- After the core has died, its card still says "running" with a clock that goes on, and "Stop" can still be pressed.
- While it closes, the app says for a moment that Cakrawala does not answer, although it ended the core itself. A screen reader does not hear it.
- From a card to its panel it takes 14 times Tab.
- Right after opening, the cards change their size once, when the results arrive.
- A screen reader hears nearly the same sentence twice at "Auto-run": its name and its tooltip.

### Pictures

**Unclear, from the first half:** some pictures were older than they should be. A clock on a card said 9.5 s at 14 seconds, and once 8.4 s after 84, while later pictures were right again. What UI Automation read was right all the time. Either Windows holds back the picture of a window beyond the screen, or the app does.

In the second half that way of taking pictures gave only white, also after 25 seconds, a click, another size, another place, on a hidden desktop, with the older build, and on the other graphics chip. The board could be read all the time, and the pictures that the app takes of itself were right. So it is Windows that keeps the picture back, and white says nothing about the app. Why is not known. What a window on the screen shows was not tried.

### The first start

Written down from the start of the program:

| | Window | Can be read |
| --- | --- | --- |
| A copy that never ran | 14.2 s and 10.4 s | 12.0 s in the second case |
| The first runs of other new builds | not written down | 2.3 to 3.6 s |
| Every later start | 0.57 to 0.75 s | 0.95 to 1.2 s |

So only the first start of a new copy is slow. Most likely Windows checks a program there that is new and not signed. That is not proven. A start after the computer was restarted was not measured, and the core was a debug build.

## 2. Hard endings

Closed while uv was fetching packages: the app was gone after about 0.2 seconds and everything it had started after 0.4, three times out of three. After the next start the card said "was stopped", and the run could go on.

The second half:

| | Everything gone after |
| --- | --- |
| Killed while a step runs that started programs of its own (7 programs), twice | 255 and 240 ms |
| Closed at the same place, twice | 420 and 425 ms, with the last build 363 ms |
| Closed with a terminal open | about 0.4 s, with the last build 0.28 s |
| The core killed | The app says so and stays, then closes in 0.09 s |

The same folder twice gives one tab, and the second window says so. Two starts at the same moment: one has both tabs, the other says so. A folder `Zwei Cafés` was allowed, ran its 4 steps in 18.6 s, and saved `-- ça va`.

## 3. Mark 6

`hand.ps1` reads the app through the COM interface of UI Automation. The older one of .NET sees nothing inside a Flutter window. Narrator itself was not started, because it would speak on the owner's computer.

What was read, for example: `Button 'daily, Light, sql, O(n log n), sales, output, ✓ 42 rows, 58 MB'`, and in the question every line, `Button 'Allow'` and `Button 'Do not allow'`.

A trial page with every combination that we use showed what Flutter 3.50.4 passes on to Windows:

| What we said | What Windows was told | Now |
| --- | --- | --- |
| A button is on or off | Only that it is a button | It is something to tick, which does have a state |
| A tab | A text that is selected | A button that is selected, with "tab" after its name |
| The chosen card | Only that it is a button | "chosen" comes after its name |
| The keys of the board, as a hint | Nothing. This goes for every hint | They are in its tooltip, which Windows reads with the name |
| A question that opens | The keyboard was on something without a name | The keyboard is on "A question before it runs" |

The first four change only what is said on Windows, the last one on every system. No word or look on the screen changed. `app/test/parts/heard_test.dart` failed before the repair for each of the five.

Flutter also has no heading and no progress bar for Windows: both arrive as a plain group or text. The hint in an empty field is not said either.

### Read again on Windows

All five are there now, and the new row at the top as well: `Button 'Light. How heavy this project is' shut`, the weights line by line, `Auto-run` with its state. The text of the editor is told as the value of `Edit 'nodes/daily.sql. Escape and then Tab leaves it'`. Small windows had no name when they opened. That is repaired, and `heard_test.dart` failed before.

The terminal is only `Edit 'Terminal. F6 leaves it'`, without its text.

### Read out

Windows says it when a card is chosen, when its state changes, and when the keyboard moves. **Failed:** a sentence that should be read out by itself, such as "daily moved to column 10, row 9" or "Cakrawala has ended", only told Windows that a name had changed. That is all Flutter does with `liveRegion` there.

`app/lib/system/aloud.dart` now calls out each of them on Windows. An "alert" with the words arrives: for a moved card, "2 steps done in 5.1 s, 2 unchanged", and the end of the core.

**That repair broke the closing at first.** Once a program had read an alert, closing took 4 to 12 seconds instead of 0.2, and Windows wrote down a crash in `flutter_windows.dll` (0xc0000409 at 0xf9a8a9), each time at the same place. Without an alert it did not happen. Keeping quiet while closing did not help. It is a fault of Flutter 3.50.4 when it takes its window apart. The app now ends itself at that point, after the place of the window is saved and the core has ended: 0.1 s, five times out of five, no crash.

## 4. Keyboard only

From an empty start: `+`, "Choose a folder…", Run, the question, Allow, a card, its code, Ctrl+S, Escape and Tab, Run, and the result. Enter pressed at once on the question allows nothing.

**Failed at first:** after a run the keyboard was on "Auto-run" or on "Stop", not on the button that had started it. `app/test/summary_test.dart` failed for that, and it is repaired and seen on Windows.

## Not tried

- Narrator or NVDA itself. What is written here is what they are given, not what they say.
- The dialog that chooses a folder, with keys only.
- A window on the screen, a second screen, a real change of scaling, a start after a restart.
