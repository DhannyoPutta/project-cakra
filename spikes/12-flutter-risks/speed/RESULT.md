# Marks 3, 4 and 5, and how fast the board moves on Windows

31 December 2026, Windows 11, Flutter 3.50.4, a release build of the app's own board with a core that is made up (`app/tool/speed/`). The code of the app is that of 0f59eb6f. 12 cores, a screen with 180 pictures a second, a window of 1440 × 900 at 100 %, away from the screen. Windows asked for the words for screen readers all the time, so each frame made those too.

To repeat it: `bash app/tool/speed/windows.sh 8`. The 8 is the number of rounds.

## What has to be true

| | Passes if |
| --- | --- |
| Mark 3 | The terminal gets every letter right at 25, 60 and 120 ms between two letters, also é and ü |
| Mark 4 | 95 of 100 letters are there within 33 ms, in a file of 5,000 lines |
| Mark 5 | Text that is put together step by step arrives once and complete, in the editor and the terminal |
| Our own work | At most 7 ms for a frame (`app/README.md`) |
| Moving the board | 95 of 100 frames at most 2 ms later than in an empty window right before and right after. This is the measure of mark 8 |

An overlay of the owner was running, and the graphics card was busy, also while our window was empty. Whether the overlay was the reason was not tried. So the last line counts only for a **quiet** try. That is one where, in the empty windows before and after it, 95 of 100 frames came at most 2 ms after their time. This rule was written before the runs that are counted.

## Where it stands

| | Result |
| --- | --- |
| Mark 3, letters on Windows | **Failed at first, passes after a repair** |
| Mark 4 | **Passes**, also on the busy computer. The time ends when the frame is drawn, not when the screen shows it |
| Mark 5 | **Passes**, with input programs that are imitated |
| Our own work, café | **Passes**: never more than 3.4 ms |
| Our own work, 300 cards | **Moving and zooming pass. Fails** for single frames: when a card is dragged or let go, and when a zoom ends |
| Our own work, 10,000 lines | **Fails** by a little: one frame of up to 9.5 ms |
| Moving the board beside an empty window | **Not known.** No try was quiet, in none of the three runs. To be measured again on a free computer |

These numbers are from before the repairs of the long frames (see "What made single frames long").

**Since run E, on a quiet computer with the repaired app:**

| | Result |
| --- | --- |
| Marks 3, 4 and 5 | **Pass** |
| Our own work, café and 300 cards | **Passes**: at most 2.2 and 6.7 ms |
| Our own work, 10,000 lines | **Fails** by a little, as before: one frame of up to 8.2 ms |
| Moving the board beside an empty window | **Passes** in all 48 tries of zooming, moving and dragging, with the café and with 300 cards |
| The moment when a zoom ends or a card is let go | The café passes in 53 of 54 quiet tries. **300 cards fail** in most: up to 6.7 ms later than an empty window |

The owner decided on 31 December 2026 that the two that fail, 10,000 lines and 300 cards at the end of a movement, stay as they are.

## The runs

| Run | Ended | Rounds | |
| --- | --- | --- | --- |
| 0 | 07:20 | none complete | Stopped by itself: "it waited 3 seconds for nothing". Not counted |
| A | 07:41 | 8 | Counted |
| B | 07:44 | 3 | Counted |
| C | 07:50 | 3 | Counted. The end of a zoom has a part of its own |

Between run 0 and run A the program was changed, with some trial runs, which are not counted. No game was open. In A, B and C nothing went wrong, and the proof held: a delay of 20 ms, built in on purpose, was found as 20.0, 20.5 and 20.0 ms.

**Run 0 was a mistake of the test, and the app lost no move.** The test moved the board by a fixed distance with each message of its mouse. A screen with 180 pictures a second got many more messages, so all cards went out of the window, and the test then pressed beside it. Now the distance depends on the time.

## What counts

Our own work, the letters and the text do not wait much for the graphics card, or passed in spite of it.

### Letters

From the letter to the end of the drawing of its frame, in milliseconds, for A / B / C. 2,800 letters for each language and 294 for each speed of the terminal.

| | Median | 95 of 100 | Worst of all | Our own work, 95 of 100 |
| --- | --- | --- | --- | --- |
| SQL, 5,000 lines | 10.7 / 10.5 / 10.5 | 13.5 / 13.7 / 13.4 | 21.4 | 2.1 / 2.2 / 2.1 |
| Python, 5,000 lines | 9.4 / 9.4 / 9.5 | 12.1 / 12.1 / 12.4 | 16.2 | 1.7 / 1.8 / 1.8 |
| Terminal, 25 ms | 10.7 / 10.9 / 8.6 | 24.3 / 23.4 / 23.7 | 41.3 | 0.5 / 0.5 / 0.5 |
| Terminal, 60 ms | 9.4 / 9.0 / 9.8 | 20.4 / 23.7 / 17.5 | 41.5 | 0.5 / 0.4 / 0.4 |
| Terminal, 120 ms | 9.1 / 9.7 / 9.5 | 13.8 / 11.2 / 17.6 | 36.7 | 0.3 / 0.4 / 0.3 |

An empty window that draws only a line for each letter needs 4.5 to 5.1 ms in the middle, and 6.7 to 7.2 ms for 95 of 100. Every letter arrived once and in order in all 14 rounds, and each was drawn.

### Text put together step by step

32 of 32 cases were right in each run: eight ways of Japanese, Chinese and plain letters, in the editor and the terminal, with a system that answers at once and one that answers 15 ms later.

### Two faults of the terminal, both repaired

The terminal empties its hidden field half a second after the last letter.

- A letter that came just then typed **the whole line into the shell once more**. In a trial run it happened in all three rounds at 120 ms. The app had forgotten the old text before Windows had heard of it.
- When a letter was followed by a Japanese or Chinese word, the field was emptied in the middle of the word.

Each has a test that failed first (0f59eb6f).

### Our own work in each frame

Milliseconds in Dart, A / B / C. 300 cards are the café fifty times, with a chart each.

| | 95 of 100 | Worst of all | Tries with a frame above 7 ms |
| --- | --- | --- | --- |
| Café, zoom | 0.4 / 0.4 / 0.5 | 1.0 | none |
| Café, a zoom ends | – / – / 0.2 | 0.6 | none |
| Café, move the board | 0.5 / 0.5 / 0.5 | 0.8 | none |
| Café, drag a card | 0.7 / 0.7 / 0.7 | 2.0 | none |
| Café, let it go | 1.5 / 1.6 / 1.6 | 3.4 | none |
| 300 cards, zoom | 1.5 / 1.5 / 1.5 | 4.9 | none |
| 300 cards, a zoom ends | – / – / 1.8 | **26.2** | 9 of 9 |
| 300 cards, move the board | 1.1 / 1.0 / 1.0 | 2.5 | none |
| 300 cards, drag a card | 4.9 / 5.3 / 4.9 | **11.9** | 10 of 14 |
| 300 cards, let it go | 7.4 / 8.3 / 7.7 | **16.1** | 55 of 56 |
| 10,000 lines | 7.9 / 9.2 / 9.5 | **9.5** | 8 of 14 |

- **A zoom ends:** 150 ms after it the board draws all cards sharp again, in one frame of 12.8 to 26.2 ms. Nothing moves at that moment. Runs A and B missed it, because it fell into the empty window after the zoom. There it is seen too, with 12.9 to 17.7 ms.
- **A card is let go:** one frame, nearly always the second one, takes about 10 ms.
- **10,000 lines** were in the terminal 66 to 79 ms after the first piece was sent. The core that is made up sends them as fast as it can. That takes only 5 to 7 frames, so "95 of 100" is the worst one there.

## What made single frames long

Afterwards, on the same day and on Linux only, the cause of each long frame was looked for with a profiler. Then most of them were repaired (88a8a73b to f53498a4). All pictures stayed the same: 256 files, with 300 cards at 16 moments, all kinds of charts from near and from far, the terminal, dark and light, and the words for screen readers. They are the same byte for byte before and after.

| | Why it took long | What is different now | What its test counts |
| --- | --- | --- | --- |
| A zoom ends | All 50 charts were built and laid out again, only to leave out their small words from far away | The small words are only not painted | Nothing of a chart is built when a zoom ends |
| A card is dragged | To find a free place for it, all cards were looked at 276 times | Only the cards that stand near | All cards are looked at 12 times |
| A card is dragged or let go | The way of every wire was looked for again | Only that of the wires near the card | 9 of 100 wires in the middle, 20 at most, instead of all |
| The core answers after a card is let go | It says the whole project again. All cards were made anew, and cards and charts were compared by writing them as text | Things are compared as they are, and cards that say the same stay | Nothing is written as text, and no card is made anew |
| 10,000 lines | Each frame shows lines that are all new, and each new piece of text has to be laid out once | **Nothing.** See below | |

The same program on Linux, before (8cf22809) and after (f53498a4). The longest frame of our own work, in milliseconds, 3 rounds:

| 300 cards | Before, a usual try | After, a usual try | Before, worst of all | After, worst of all |
| --- | --- | --- | --- | --- |
| A zoom ends | 51.1 | 4.3 | 68.4 | 10.6 |
| Drag a card | 29.0 | 8.8 | 32.0 | 11.0 |
| Let it go | 21.0 | 12.6 | 50.2 | 21.2 |

**These are not the numbers of mark "our own work".** The container on Linux has no graphics card and takes two to three times as long as Windows, and other work ran on the computer. Only before and after can be compared. By that measure all three could be below 7 ms on Windows in a usual try, but letting go of a card is the closest to it, and its worst frame may still be above. That is a guess until `windows.sh 8` runs again.

**10,000 lines stay as they are.** Two other ways to lay out text were tried, with the real fonts. In the last two rounds one line cost 34 to 36 microseconds as it is now, 35 to 38 word by word, and 59 to 68 as one piece with all its colours. So nothing that looks the same is faster. What would help can be seen: the terminal could show the newest lines a frame or two later while a program writes very fast. That is for the owner to decide. It is one frame of up to 9.5 ms on Windows, while nobody can read the lines anyway.

**What is left when a card is let go** is spread over the whole board, which is built again as a whole after each change. No single part of it is large any more. To build only the parts that changed would be a larger change of `lib/board.dart`.

### Again on Windows after the repairs

Run D, 31 December 2026, 4 rounds with the code of b27b313c. The overlay was still running, and no try was quiet. The proof held (18.8 and 20.0 of 20 ms). All letters arrived, and 32 of 32 texts put together step by step were whole.

| 300 cards, worst frame of our own work, ms | Before | Run D |
| --- | --- | --- |
| A zoom ends | 26.2 | **4.1** |
| Drag a card | 11.9 | **5.0** |
| Let it go | 16.1 | 8.8, still above 7. 95 of 100 are within 4.4 |

The café stays within 2.3 ms. 10,000 lines have one frame of up to 11.5 ms, which was not changed.

### Run E, on a quiet computer

Run E, 31 December 2026, 19:35 to 19:42, 8 rounds with the code of b3b0e747. No game was open, and the proof held (20.01 of 20 ms). Nothing went wrong. **The screen was another one than in the runs before:** 60 pictures a second at 150 %, so 2160 x 1350 pixels, instead of 180 at 100 %. So its times cannot be put beside those of A to D, except our own work.

| Letters, ms | Median | 95 of 100 | Worst of all | Our own work, 95 of 100 |
| --- | --- | --- | --- | --- |
| SQL, 5,000 lines | 14.2 | 22.9 | 25.0 | 1.7 |
| Python, 5,000 lines | 13.4 | 22.0 | 24.5 | 1.5 |
| Terminal, 25 / 60 / 120 ms | 10.9 / 14.0 / 16.3 | 21.8 / 21.0 / 22.0 | 23.4 | 0.4 |
| Empty window | 8.7 to 9.3 | 17.4 to 17.7 | 18.8 | 0.2 |

All letters arrived, and 32 of 32 texts put together step by step were whole. A letter waits up to 16.7 ms for the next picture of such a screen.

"Later" is by how much 95 of 100 frames came later than in the empty windows around them. Only quiet tries are in the last two columns.

| Frames, ms | Our own work, worst | Drawing, worst | Later, median / worst | At most 2 ms later |
| --- | --- | --- | --- | --- |
| Café, zoom | 1.8 | 5.0 | 0.0 / 0.4 | 8 of 8 |
| Café, a zoom ends | 0.6 | 41.6 | 0.3 / 38.7 | 23 of 24 |
| Café, move the board | 0.8 | 2.5 | -0.2 / 0.2 | 8 of 8 |
| Café, drag a card | 2.2 | 5.7 | 0.1 / 2.0 | 8 of 8 |
| Café, let it go | 2.2 | 2.8 | 0.3 / 1.9 | 30 of 30 |
| 300 cards, zoom | 3.2 | 7.3 | 0.0 / 0.4 | 8 of 8 |
| 300 cards, a zoom ends | 3.4 | 8.1 | 3.7 / 6.7 | **1 of 22** |
| 300 cards, move the board | 1.1 | 5.4 | -0.1 / 0.4 | 8 of 8 |
| 300 cards, drag a card | 3.4 | 6.1 | 0.4 / 1.1 | 8 of 8 |
| 300 cards, let it go | 6.7 | 6.1 | 3.3 / 5.6 | **13 of 32** |
| 10,000 lines | **8.2** | 6.3 | 20.8 / 31.8 | 0 of 8 |

- **One frame of the café took 41.6 ms to draw**, once in 24 ends of a zoom. The reason is not known.
- **300 cards at the end of a movement** are later although our own work and the drawing stay below the 16.7 ms of a picture. The reason is not known. While something moves, nothing is late.
- **A try right before this one crashed at its start**, before it measured anything. The build had put parts of the window from the morning together with newer ones. It was a fault of `windows.sh`, which did not compile them anew as `just app-windows` does, and the app does not have it.

## What does not count

This is about the runs A, B and C. Run E has these numbers from a quiet computer.

The time between two frames, in milliseconds. Even the empty window was late: the screen shows a new picture each 5.6 ms, and in the empty window 95 of 100 came within 29.8 ms in a usual try. So these numbers cannot tell the app from the rest of the computer.

| | Median, A / B / C | 95 of 100, A / B / C | Worst of all |
| --- | --- | --- | --- |
| Café, zoom | 4.5 / 4.9 / 4.6 | 26.9 / 25.4 / 26.9 | 30.3 |
| Café, a zoom ends | – / – / 4.4 | – / – / 26.8 | 28.6 |
| Café, move the board | 4.8 / 4.8 / 4.7 | 26.5 / 26.3 / 26.3 | 43.3 |
| Café, drag a card | 4.5 / 5.0 / 3.9 | 28.1 / 27.8 / 28.1 | 33.1 |
| Café, let it go | 4.7 / 5.3 / 4.6 | 26.7 / 26.3 / 26.6 | 28.5 |
| 300 cards, zoom | 5.8 / 5.9 / 5.8 | 27.6 / 27.1 / 26.2 | 30.4 |
| 300 cards, a zoom ends | – / – / 6.2 | – / – / 28.2 | 30.3 |
| 300 cards, move the board | 4.9 / 5.3 / 5.1 | 26.7 / 26.3 / 26.6 | 27.8 |
| 300 cards, drag a card | 5.6 / 5.6 / 5.6 | 25.9 / 25.2 / 25.9 | 30.3 |
| 300 cards, let it go | 4.9 / 5.1 / 5.0 | 26.1 / 26.0 / 26.3 | 30.2 |
| 10,000 lines | 15.6 / 16.9 / 15.0 | 25.8 / 26.8 / 19.3 | 29.8 |

The drawing on the graphics card has the same trouble. In the middle it takes 0.2 to 0.4 ms for the usual empty window, 1.6 to 2.3 ms for the café and 3.8 to 5.2 ms for 300 cards. 95 of 100 frames of the board take 22 to 26 ms at most, and those of a usual empty window 28 ms. So it is not known whether 300 cards are drawn in time on a free computer.

## Not known

- Moving the board on a quiet computer whose screen has 180 pictures a second.
- Why 300 cards are later at the end of a movement.
- The way of a letter before Flutter hears of it, and from the end of the drawing to the screen. From 14 ms up to the 33 ms of mark 4 there are 19 ms left for that.
- A window that stands on the screen and has the keyboard.
- A real input program for Japanese or Chinese, and a real keyboard.
- The real core and a real shell. Here a made-up core answers at once.
- How fast it is without the words for screen readers, and how much memory it takes.
- The speed on a Mac was not measured. On Linux the program ran only in a container without a graphics card, so nothing is known about the drawing there.
