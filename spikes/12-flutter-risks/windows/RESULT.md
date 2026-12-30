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

Not finished. A game started at about 05:17, and everything on Windows stopped.

| | Result |
| --- | --- |
| 1. The café | **Passes so far**: allow, run, live progress, results, picture on its card. The rest is still to do |
| 2. Hard endings | **Passes so far**: closing while packages are fetched, three times. The rest is still to do |
| 3. Mark 6 | **Failed at first.** Name, grade and state of the cards, the names of the buttons and tabs, and the question were there. What was missing is below. It is repaired and tested on Linux, but not yet read again on Windows |
| 4. Keyboard only | Not tried yet |

## 1. The café

- The window is there after 0.9 seconds, and 0.3 seconds later the whole board can be read. The very first start of all was slower: after 5 seconds the picture was still white, with the right title. Whether that comes from Windows checking a new program is not known.
- "Run 4 steps" opens the question with the folder, both Python programs and the line about the missing sandbox. After "Allow" the cards go through "running", "packages", "needs forecast" and their results.
- All steps were done after 2 min 37 s. Of that, 94 seconds went to fetching the packages of `forecast` and 57 to those of `chart`. `forecast` itself took about 3 seconds and `chart` about 5. Three earlier runs were closed while they were still fetching, so some of it was there already.
- The picture of `chart` stands on its card and in the Result tab, and `shopping` shows 15.0.
- Beside a picture from Linux, taken before a run, the board looks the same: letters, places, colours, lines. Only the frame of the window differs. This was looked at by eye and at 100 % only.

**Unclear:** some pictures were older than they should be. A clock on a card said 9.5 s at 14 seconds, and once 8.4 s after 84, while later pictures were right again. What UI Automation read was right all the time. Either Windows holds back the picture of a window beyond the screen, or the app does.

## 2. Hard endings

Closed while uv was fetching packages: the app was gone after about 0.2 seconds and everything it had started after 0.4, three times out of three. After the next start the card said "was stopped", and the run could go on.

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

## Still to do

- A chart added, the editor and saving, the text of the editor for a screen reader, the terminal, story, views, history, a second project as a tab, light and dark. 125 % and 150 %: there is one screen here, at 100 %, so this needs a trial build that is told another scaling.
- Killing the app, starting it twice, a folder with spaces and `é`.
- Reading the repaired app on Windows, and whether Windows says it when a card moves or changes its state.
- Everything with the keyboard only.
- Why some pictures were old, and why the first start was slow.
