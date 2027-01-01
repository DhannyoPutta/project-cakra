# The door of the core

The Rust core does the work. Whatever shows it is a launcher: our app, the web page, or something that you make, in any language (D64). All of them use what is written here and nothing else.

The core counts, grades, reads files and finds the words. A launcher asks, draws, and says what somebody clicked. If you catch yourself working out a grade or reading a project file, look here first.

**This is door 1.** It is a draft until the first release. After that, the number grows with each change that an older launcher would not get along with. New calls and new fields are no such change, so ignore what you do not know.

`spikes/12-flutter-risks/other-launcher/launcher.py` is a small launcher with nothing but Python's standard library.

## Start it

```
cakrawala board --launcher [--terminal] [FOLDER]
```

It prints one line of JSON, and later only answers about the settings. It always has `door`, and one of these:

| Line | What it means |
|---|---|
| `{"door": 1, "address": "http://127.0.0.1:40123", "key": "…"}` | It runs, with the project of the folder as its first tab. Without a folder, no project is open yet. |
| `{"door": 1, "opened": "cafe is now a tab in the Cakrawala that you have open.", "is_seen": true}` | One core was running already and took the project in. This one ended. It is also how a launcher opens a folder that the user chose: start it once more. `is_seen` is false if the other one has nothing open that shows it. Then say the sentence. |
| `{"door": 1, "problem": "…"}` | It did not start. |

Keep its input open. When that closes, the core stops all runs and ends, also if the launcher crashed. Ctrl-C does the same.

Read what comes on its error output, or throw it away. If nobody does and it is a pipe, the core stands still once that is full.

One core runs for each user, and it finds the others through a folder in their home. Where that cannot be written, each start is a core of its own and gives a new `address`, never `opened`.

`--terminal` lets the launcher open shells. Without it, the calls for that refuse, unless the user switched the terminal on in the settings.

## The settings

What holds for every project is in `settings.toml` in the user's own folder. No call reads or changes it, because then whoever gets hold of the key could take a limit away or switch the terminal on. Write a line of JSON to the input of the core instead, and it prints one with the same `id`:

```
{"id": 1, "settings": {}}
{"id": 1, "settings": {"ask_from": "extreme", "time": null, "memory": "8 GB", "disk": null, "terminal": false, "file": "/home/you/.local/share/cakrawala/settings.toml", "version": "0.1.0"}}
```

A line changes what it names. What it does not name stays, and so do the notes of the user in the file.

| Setting | What it can be |
|---|---|
| `ask_from` | Steps from this weight on ask before they run: `light`, `medium`, `heavy`, `extreme`, or `never`. |
| `time`, `memory`, `disk` | The most that one step may take: a text such as `2 h` or `8 GB`, or `none`. `null` is as usual: no limit, and for memory 80% of the computer. |
| `terminal` | Whether launchers have a terminal. It counts at once. `false` ends what runs in the terminals, so ask before (`GET /api/terminals`). |

The weight and the limits count from the next run on. If something is wrong, the line has `problem`, a sentence for the user, and nothing changed. That is also so if the file has a mistake that somebody wrote by hand. An `id` of `null` means that your line could not be read.

## New projects

They come on the input too, because only the launcher may name a folder. One line asks for one thing:

```
{"id": 2, "place": {"data": "/home/you/Sales 2027.csv"}}
{"id": 2, "place": {"name": "Sales 2027", "folder": "/home/you/Cakrawala/Sales-2027"}}
{"id": 3, "new": {"name": "Sales 2027", "folder": "/home/you/Cakrawala/Sales-2027", "data": "/home/you/Sales 2027.csv"}}
{"id": 3, "project": {"at": 1, "name": "Sales 2027", "folder": "/home/you/Cakrawala/Sales-2027", "step": "sales_2027", "left_out": 0}}
```

| Line | What it does |
|---|---|
| `place` | Says what a project would be called and where it would be, and makes nothing. Takes a `name`, `data`, or both, and as `around` the folder that it should go into, else that is `Cakrawala` in the home folder. The folder of the project is not there yet. |
| `new` | Makes the project and opens it as a tab. `data` is a file or a folder, and is copied. Without it the project is empty. `step` is the name of that data, and `left_out` says how many files of a folder stayed away: hidden ones, links, and names that do not work on every system. |
| `example` | `{name, folder?}` opens a copy of `cafe`, `restock` or `taxi`. |
| `cancel` | The `id` of a `new` that nobody wants any more. That one then answers with a problem, if it was not done already. |

A folder has to be a complete path, and not be there yet or be empty. If something goes wrong, or the launcher ends meanwhile, nothing stays behind. To copy much data takes a while, and other lines are answered in the meantime, so go by the `id`.

## Ask it

Everything is HTTP on this computer, with JSON in both directions.

- A body is JSON with the header `Content-Type: application/json`, or it is refused. Only pictures and pages are sent as they are.
- Each request needs the header `Cakrawala-Key` with the key. Keep the key out of addresses, logs and saved files. Whoever has it can run the projects of the user.
- Go there directly. Many libraries use the proxy that is set in the environment, also for this computer, and then the key and everything you show goes through it.
- Send no `Origin`, or the address of the core itself.
- Each answer to a request with the right key has a header `Cakrawala-Proof`, also a refusal. It stays the same as long as the core runs. If you had one and it is missing or different, another program has taken over the address: stop, and send the key no more.
- A refusal has a status from 400 on and `{"error": "a_word", "message": "A sentence for the user."}`. Show the message as it is. `no_key`, `wrong_host` and `wrong_origin` come without a proof and do not get better with another try.
- Names, texts and values come from projects, and those can be from strangers. Show them as plain text. Never as HTML, never as something to run.
- Unknown fields in the JSON that you send are refused. Unknown ones in the address are not, so a mistake there goes unnoticed. Unknown fields in an answer are news from a newer core.

## Hear what changes

`GET /api/changes?at=1&beside=2` stays open and sends events, as server-sent events do. `at` is the tab that you show and `beside` a second one. Both can be missing.

| Event | Data |
|---|---|
| `tabs` | The row of all tabs, as `GET /api/tabs` gives it. |
| `state` | Everything about the project `at`, whenever something other than progress changed. |
| `run` | `run` and the `steps` of the run with how each stands, several times a second while one goes on. Put them over the last state. |
| `state beside`, `run beside` | The same for the second one. |

Lines that begin with `:` say nothing. Whoever is slow gets only the newest. After a break, connect again and forget what you had.

## For all projects

| Call | What it does |
|---|---|
| `GET /api/tabs` | `tabs` (each with `at`, its number in all calls), `running` (projects, each with `name` and `folder`, in which something runs that stops when the core ends, also if their tab is closed: ask before you end it), `wanted` (the tab that somebody just asked for), `arrangement`, `has_terminal`. |
| `GET /api/changes` | See above. |
| `GET /api/terminals` | `busy`: the projects, each with `name` and `folder`, in whose terminal a program runs, also in the background or with a closed tab. It stops when the core ends, so ask for this just before that. No event tells it. |
| `GET /api/known` | Projects that were open before: `id`, `name`, `folder`. |
| `POST /api/open` | `{id}` of a known one. Gives `{at}`. No call takes a path. For another folder, start the core once more. |
| `POST /api/close` | `{at}`. What runs there goes on. |
| `GET /api/parts` | Every ready-made part for cards, with its settings. |
| `POST /api/areas` | Remembers where the areas of the launcher are. |
| `GET /api/look`, `POST /api/look` | `theme` (`dark`, `light`, `computer`), and `dark` and `light`, what is behind the cards there: a name, `#rrggbb`, or nothing (`""`) as long as nobody chose. `size` is how large everything is, in percent, from 50 to 400. A post has only what changed. |
| `POST /api/page` | Gives a `path` where a browser gets this page once. Take out first what could reach the network, as `app/lib/clean.dart` does. |

## For one project

All of these begin with `/api/at/{at}`. The names of the shapes are those in the source, which says every field.

**The state and runs**

| Call | What it does |
|---|---|
| `GET /state` | The same as the event `state`. `mistakes` means there are no steps to show. `question` has to be answered with `/allow` before anything of the project runs. |
| `POST /allow` | `{id}` of the question that the user saw. |
| `POST /look` | `{}`. Looks at the project again. |
| `POST /run` | `{step?, heavy?}`: one step and what it needs, or everything. Gives `started`, or `asks` about heavy steps. Then ask again with `heavy`: `{id, allow}`, where `allow` says whether they may run. |
| `POST /dismiss` | `{id}`. The question about heavy steps gets no answer. |
| `POST /stop` | `{}`. Ends the run. |
| `POST /light` | `{on}`. Whether light SQL runs by itself. |

**Changing it**

| Call | What it does |
|---|---|
| `POST /change` | `{change, place?}`: `Change` in `edit/steps.rs`, told apart by `do`. Gives `undo`, a number, after a delete or a disconnect. |
| `POST /undo` | `{id}` with that number. |
| `POST /places` | `{cards: {name: {after?, before?, by: [x, y]} or null}}`. Where cards stand. |
| `POST /wires` | `{wire, colour}`: `wire` is `{from, result?, to, input?, answer?}` as in `wires` of the state, or the one to a chart, with the name of its card in `to` (`chart-NAME`), no `input`, and the name of the result. `colour` is `blue`, `teal`, `purple`, `pink` or `orange`, or `null` for a wire as usual. Gives `placed`, and so does `/places`: a state with a smaller one is from before that. |
| `POST /cards` | `{open: [names]}`. The cards that show their settings. |
| `POST /views` | `Change` in `views/change.rs`. Gives `view`, the name of its file. |
| `POST /charts` | `{change, place?}`: `Change` in `views/charts.rs`. Gives `chart`, and `undo` after a delete. |
| `GET /data` | Files of the project that can be data. |

**Reading a step**

`past` is the number of an earlier run, and then the answer is from there. All calls that read take it, except `/section`, `/log` and `/why`, which always answer for now. `result` can be left out if there is only one.

| Call | What it does |
|---|---|
| `GET /steps/{step}/rows` | `?result=&from=&most=&past=`: some rows of a table. |
| `POST /steps/{step}/rows` | `Sifting`: the same, sorted or only some of them. If that means reading a lot, it says so first and wants `knows: true`. |
| `POST /steps/{step}/copy` | `{ result?, past?, sift, knows? }`: the start of a table as text with tabs, to paste it elsewhere: `{ text, rows, has_more }`. At most 100,000 rows and 8 MB, and always whole rows. Reading a lot asks first, except for the start of the table as it is. |
| `POST /steps/{step}/csv` | The same question. All rows as a CSV file, in the order and with the filters of `sift`, and each value as it is. As with `rows`, a lot to read is `{ asks }` first, and wants `knows: true`. The file comes in pieces. If it breaks off, the answer ends without its end, and nobody may take that for the whole table. That also happens to whoever takes nothing of it for some minutes. Two are written at a time, and a third is refused with `busy`. |
| `POST /steps/{step}/values` | `Column`: which values a column has. |
| `POST /steps/{step}/spread` | `{ result?, past?, knows? }`: what all columns are like: `{ rows, more_columns, columns: [{ name, type, is, missing, different, low, high, mean, quarters, low_day, high_day, odd, bins, bin, values, gaps }] }`. `is` is `number`, `day`, `value` or `other`. `bins` has how many values are in each of not more than 40 equal parts from `low` on, `bin` is how wide one of them is, and `gaps` how many are missing in each of 200 equal parts of the rows. Reading a lot asks first. |
| `GET /steps/{step}/drawn` | `Layer`: one layer of a chart from a table. |
| `GET /steps/{step}/text` | `?result=&past=`. A text. |
| `GET /steps/{step}/image` | `?result=&name=&past=`. The bytes of a picture. |
| `GET /steps/{step}/things` | `?result=&past=`. All files of a result: `{names, bytes, left_out, is_alone}`. `left_out` counts the hidden ones and links, which nobody can ask for. A result that is one file has `is_alone`, and its file has no name in the calls below. |
| `GET /steps/{step}/thing` | `?result=&name=&read_as=&past=`. What a file is: `{kind, words, shape, why, bytes, can, about}`. `shape` says how one moves through it, and `can` as what else it can be read, with the `kind` for `read_as`. |
| `POST /steps/{step}/thing` | `{result?, name?, read_as?, past?, knows?, ask}`: a part of it. What `ask` can be depends on its kind (below). As with `rows`, a lot to read is `{asks}` first, and wants `knows: true`. |
| `GET /steps/{step}/told` | `?result=&past=`. The tables of the project with a column that names its files, such as their labels, the nearest ones first: `[{step, result, file, columns: [{name, type, is_number}]}]`. |
| `POST /steps/{step}/told` | `{result?, past?, from: {step, result?}, file, columns, knows?}`: what such a table says. `{things, columns, rows, lost, again, has_more}`: `things` are places in the list of files, and each column has `numbers`, or `words` and which of them each file has in `at`. `lost` rows name no file, and `again` ones name a file for the second time. |
| `GET /steps/{step}/named` | `?result=&past=`. The other way round, for a table: the folders with the files that one of its columns names, such as the pictures of the wrong guesses: `[{step, result, file}]`. |
| `GET /steps/{step}/beside` | `?result=&name=&past=`. The files of other steps that one moves through like this one, the nearest steps first, such as the genes and the reads for a genome: `[{step, result, name, kind, bytes}]`. At most 40, and only the first 50 files of a folder are looked at. |
| `GET /steps/{step}/file` | `?result=&past=`. A result as a file. |
| `GET /steps/{step}/style` | How a chart looks, if a step says it. |
| `GET /steps/{step}/section` | What the project file says about it: `file`, `line`, `text`. Also while it has mistakes. |
| `GET /steps/{step}/log` | What it printed in its last run, not in an earlier one. |
| `GET /steps/{step}/why` | Why it stands as it does. |
| `GET /steps/{step}/code`, `POST` | The code, or `{text, before, other?}` to save it. `before` is the `version` that was changed. If the file has something else by now, nothing is written and `now` has it. |
| `GET /steps/{step}/story`, `POST` | The same for the text that explains a step. |
| `POST /steps/{step}/story/pictures` | The bytes of a picture for it. Gives `path`. |
| `GET /stories/pictures/{name}` | One of these. |
| `POST /stories/cards` | `{texts, past?}`: what is on the cards with these texts. |
| `POST /stories/card` | `{text, shows}`: the text of a card that shows something else. |
| `POST /figure` | `{show, past?}`: what a ready-made part shows, counted by the core. |
| `POST /figure/row` | `{show, at: [x, y], past?}`: the whole row behind one point. |

**What `ask` can be**

Each format is one file in `crates/engine/src/looking/`, which says every field.

| Kind | `ask` |
|---|---|
| `lines` | `{is: "from", from, most, only?}` the lines from the one with this byte on, `{is: "before", before, most, only?}` those that end before it: `{lines: [{at, text, is_cut, level, kind, number}], from, to, all}`. `only` is `{level?, kind?, words?}`. `{is: "find", words?, from, back?, only?}`: `{at}`. `{is: "sum"}` counts all of it: `{lines, levels, places, kinds, has_more_kinds}`, and from then on lines have their `number`. Words are looked for in the first 256 KB of a line. Around a line longer than 16 MB, also a part can ask first. |
| `tree` | `{is: "sum"}`: `{is_lines, count, fields, has_more_fields, broken, broken_lines, first_broken}`, where each field has its `way` (`null` for what stands in a list, and names end with `…` after 100 letters). Fields deeper than 50 and all after 2 MB of them are left out, and `has_more_fields` says so. `is_lines` is false with a `count` above 1 when values stand one after the other over several lines. `{is: "children", at?, from?, most}` what is in the branch at this byte, or without `at` the file itself: `{children: [{number, key, at, end, kind, words, is_cut, count, first}], broken}`, where `first` has the first few in a branch as `{key, kind, words, is_cut, count}`. `{is: "value", at}`: `{text, is_cut}`. `{is: "find", words?, field?, kind?, is_missing?, from?, back?}`: `{at, way}`, with the number of each branch on the way. Words are looked for in the first 256 KB of a text. The first question reads all of it. |
| `bytes` | `{from, most?}`: `{from, base64}`. `about` has `named: {is, then}` for a format that nothing here opens, such as `packed with gzip`, and what a step can do about it. |
| `numbers`, `scan` | `about` has `shape`, `type`, `all`, `there` and `scale`, and of a scan `sides`, `unit` and `time_unit`. A plane is `of: {down, across, at}`: two directions, and a place in each one. `{is: "window", of, rows: [from, to], columns, most: [down, across], mean?}`: `{from, step, high, wide, low, top?, mean?, odd, values?}`, where each place stands for `step` rows and columns. `low`, `top` and `mean` are 32-bit floats in base64, `values` 64-bit ones if there are few, and `odd` has a byte for each place: 1 NaN, 2 infinite, 4 not in the file, 8 no number at all. `{is: "sum", of}` and `{is: "all"}`: the ends, the middle 98%, the spread, and rows and columns that stand out. `{is: "place", at}`: `{value, words, odd}`. |
| `pdb`, `xyz`, `ply`, `stl`, `obj` | `{is: "sum"}`: `what` (`atoms`, `points` or `corners`), `unit` if the file has one, `points` and `faces` in the file and how many points are `kept`, `origin`, `low` and `high` as they are in the file, and `middle` with 98% of them, counted from `origin`. `by` has the ways to group them (`part`, `chain`, `element`, `material`), `chains` the parts of each chain with a measure, which is how sure a program is if `is_guessed` is true and else how much an atom moves. `heights` has 120 steps along x, y and z, `shape` the area, the open edges and what is inside (`null` unless it is closed and all faces look the same way), and `trouble` what could not be read. `{is: "part", most, model?, within?: [low, high], hide?: {by, groups}}`: at most so many points or faces, in base64: `ids` (u32), `points` (f32, counted from `origin`), `colours` (3 bytes each), `measures` (f32, of atoms), `faces` and `bonds` (u32, places in this answer), `by` (u16 for each point, or for each face if there are some), and `shown` of `all`. `{is: "one", at, near}`: a point by its id, with its `words`, `place` and `facts`, and the 12 nearest of `near_all` points up to `near` away. |
| `picture` | None. `/image` gives it. |
| `wav`, `edf`, `signal_numbers` | All that is measured one after the other. `from`, `to` and `at` are seconds, or the number of a value if `about` has no `has_time`. `{is: "window", channels, from, to, places}`: for each channel `low` and `high` of each place, NaN in a gap, or `runs: [{at, every, values}]` where there are not more values than places. `{is: "at", channels, at}`: the nearest value of each. `{is: "stretch", channels, from, to}`: `{many, none, low, low_at, high, high_at, mean, spread, loud}`. `{is: "pitches", channel, from, to, places, rows}`: `strong` has a byte for each row and place, in steps of half a decibel, the highest pitch first and 0 for nothing; `is_exact` says whether all of the window was used. Rows of numbers are base64 with 32 bits each, the smallest part first. A window that is longer than `quick` of `about` needs all of the file once, and asks if that is a lot. |
| `fasta`, `fastq`, `sam`, `vcf`, `gff`, `bed` | In all of them, **places count from 0 and an end is the first place after it**, whatever the file does. Show them from 1. `of` is the number of a sequence. `{is: "sum"}` gives all that is known about the whole file, with its first 1,000 `sequences` and `trouble` in sentences. `{is: "names", words, from?}` finds others (not `fastq`). A search gives `{hit}`, which is `null` if there is nothing. |
| `fasta` | `{is: "span", of, from, to, places}` gives the `letters` of up to 20,000, and above that for each place the `share` of G and C, the `low` and `high` in it, and the share of `unknown` letters. `{is: "find", letters, of, from, back?}` also finds the opposite strand (`is_across`). If `is_aligned`: `{is: "rows", from, to, places, first, most}` gives rows, what `most` rows have and how many have the `same`; `{is: "place", at}` counts one column. |
| `fastq` | `{is: "reads", from, most, left?, wide, is_unsure?}` gives up to 200 reads with `signs` that always count from `!`, in the order of the file or the least sure first. `{is: "find", words, from, back?}` finds a name or letters. |
| `sam` | `{is: "span", of, from, to, places, rows}` gives how often each place was read (`low` and `high`), and up to 20,000 letters the `reads` with their rows too, `hidden` of which did not fit: all together, they differ at up to 300,000 places. Up to 2,000, they have their letters. `is_part` means that more than 1 GB of reads lies there: then it has only how often each place was read, and nothing about `reads` and what `differs`. `unknown` means that the file does not say how a read differs. `{is: "place", of, at}`, `{is: "read", at}`, `{is: "differs", of}` and `{is: "find", words, from}` say more. Copies and failed reads show, and are not counted. |
| `vcf`, `gff`, `bed` | `{is: "span", of, from, to, places, kinds?, passed?}` gives up to 3,000 `marks`, or `counts` for each place. `{is: "next", of, from, back?, kinds?, passed?}` and `{is: "find", words, from}` go on, and `{is: "one", at}` gives all of a row. |

**Earlier runs**

| Call | What it does |
|---|---|
| `GET /history` | `?before=`: the runs, the newest first. |
| `GET /history/{id}` | The state as it was in that run. |
| `GET /history/compare` | `?one=&other=`: two runs, or one and now. |
| `POST /history/{id}/star` | `{on}`. Keeps it for good. |
| `GET /history/{id}/back`, `POST` | What bringing it back would change, and then `{id}` of that answer to do it. |
| `POST /history/limit` | `{limit}`, such as `"10 GB"`. |

**What agents propose**

| Call | What it does |
|---|---|
| `GET /proposals/{name}` | `?take=`: what it changes, and what taking only these steps would do. |
| `POST /proposals/{name}/take` | `{steps, id}`. |
| `POST /proposals/{name}/refuse` | `{id, why?}`. |

**The scratchpad**

| Call | What it does |
|---|---|
| `POST /tries` | `{language}`. A new one. Its results are in the state. |
| `POST /tries/{id}` | `{language, text}`. |
| `POST /tries/{id}/run` | `{allow?}`. |
| `POST /tries/{id}/stop`, `/tries/{id}/allow`, `/tries/{id}/delete` | |
| `POST /tries/{id}/step` | `{name}`. Makes a step of it. |
| `GET /tries/{id}/rows` | `?from=&most=`. |
| `GET /tries/{id}/picture` | `?number=`, counted from 1. |

**The terminal**, only with `--terminal`

| Call | What it does |
|---|---|
| `POST /terminal` | `{columns, rows}`. Starts the shell of the project or goes on with it. Gives `shell`, its number. |
| `GET /terminal` | `?shell=&from=&beside=&beside_shell=&beside_from=`. Stays open and sends events `said`, and `said beside` about the project `beside`. Each has `shell`, `from`, `text`, `is_start`, `is_past` and `is_over`. See below. |
| `POST /terminal/keys` | `{shell, text}`. |
| `POST /terminal/size` | `{shell, columns, rows}`. |

In `text`, each letter stands for one byte, because a piece can end inside of a letter. After a break, ask again with the last `shell` and `from`. With `is_start`, clear the screen first: it is another shell, or you were too slow and something in between is lost. `is_past` is what was said before you listened, so do not answer what a program asks in it. After `is_over`, the shell has ended.

## Good to know

- The state from before a click can come once more after it. Go by the `id` of a question, not by the order.
- How a step stands is in `standing.is`: `data`, `asks_first`, `unknown`, `inside`, `up_to_date`, `would_run`, `may_run`, `waiting`, `running`, `elsewhere`, `failed`, `stopped`, `skipped`, `not_run`, `cannot_run`. `word` and `more` say it for a person.
- `wire_colours` in the state has the wires that somebody gave a colour, each as `/wires` takes it and with its `colour`. All others look as usual. How a colour looks is for the launcher to say.
- A result can come a moment after the state that says a step is done. `looks` in the state counts up when what is shown of a step can be different.
- What a chart has to draw comes as numbers, at most 20,000 points. The launcher puts them on the screen.
