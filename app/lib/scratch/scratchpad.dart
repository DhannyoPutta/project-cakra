// The scratchpad: a few lines of SQL or Python that somebody tries on the results of the project.
// No card, no file and no result changes, until one of them becomes a step.

import 'dart:async';
import 'dart:math' show max;
import 'dart:typed_data';

import 'package:flutter/widgets.dart';

import '../canvas/new_card.dart' show NameField;
import '../core/door.dart';
import '../core/here.dart';
import '../editor/editor.dart';
import '../giving/give_menu.dart';
import '../look/theme.dart';
import '../look/wear.dart';
import '../named.dart';
import '../panel/setup.dart' show codeFor;
import '../panel/sift.dart' show Rows;
import '../panel/table.dart' show TableGrid;
import '../parts/button.dart';
import '../parts/choice.dart';
import '../parts/flow.dart';
import '../parts/hint.dart';
import '../parts/message.dart';
import '../parts/photo.dart';
import '../parts/scrolled.dart';
import '../parts/sends.dart';
import '../state.dart';
import 'tries.dart';
import 'trying.dart';

/// It takes all the room there is, and scrolls itself.
class Scratchpad extends StatelessWidget {
  const Scratchpad({super.key, required this.state, required this.trying, required this.onStep});
  final Project state;
  final Trying trying;

  /// After a try became a step with this name.
  final ValueChanged<String> onStep;

  @override
  Widget build(BuildContext context) => ListenableBuilder(listenable: trying, builder: (context, _) {
    final all = trying.tries, soft = Look.of(context).words(size: Fonts.calm, colour: Look.of(context).colours.soft);
    return Scrolled.one(isText: true, about: 'Scratchpad', all.isEmpty && state.question != null
        ? const Note('You can try SQL and Python here once this project is allowed. The board asks for that when you click Run.')
        : Column(crossAxisAlignment: CrossAxisAlignment.start, spacing: Gaps.m, children: [
            if (all.isEmpty) Text('Try a few lines on any result of the project. No card, no file and no result changes.', style: soft),
            for (final one in all)
              _One(key: ValueKey(one.id), one: one, trying: trying, runsLight: state.light.isOn && state.light.trouble == null, folder: state.folder, onStep: onStep),
            Button(
              all.isEmpty ? '+ New try' : '+ Another try', kind: 'text', isOff: trying.isSending,
              onPress: () => unawaited(trying.add(all.isEmpty ? 'sql' : all.last.language)),
            ),
          ]));
  });
}

class _One extends StatefulWidget {
  const _One({super.key, required this.one, required this.trying, required this.runsLight, required this.folder, required this.onStep});
  final Try one;
  final Trying trying;
  final bool runsLight;
  final String folder;
  final ValueChanged<String> onStep;

  @override
  State<_One> createState() => _OneState();
}

class _OneState extends State<_One> {
  final _inside = FocusNode();
  late Typed _typed;

  /// What is open below: `step`, `delete` or nothing.
  String? _open;

  @override
  void initState() {
    super.initState();
    _typed = widget.trying.of(widget.one)
      ..meet(widget.one)
      ..addListener(_onTyped);
    _greet();
  }

  @override
  void didUpdateWidget(_One old) {
    super.didUpdateWidget(old);
    _typed.removeListener(_onTyped);
    _typed = widget.trying.of(widget.one)
      ..meet(widget.one)
      ..addListener(_onTyped);
    _greet();
  }

  @override
  void dispose() {
    _typed.removeListener(_onTyped);
    _inside.dispose();
    super.dispose();
  }

  void _onTyped() => setState(() {});

  /// Whoever made it wants to write in it. It can be there before the answer to that click.
  void _greet() {
    if (widget.trying.newest != widget.one.id) return;
    WidgetsBinding.instance.addPostFrameCallback((_) {
      if (!mounted || widget.trying.newest != widget.one.id) return;
      widget.trying.met();
      _inside.requestFocus();
      for (final policy in [ScrollPositionAlignmentPolicy.keepVisibleAtEnd, ScrollPositionAlignmentPolicy.keepVisibleAtStart]) {
        unawaited(Scrollable.ensureVisible(context, alignmentPolicy: policy));
      }
    });
  }

  void _setOpen(String? open) => setState(() => _open = open);

  @override
  Widget build(BuildContext context) {
    final _One(:one, :trying, :runsLight, :folder, :onStep) = widget;
    final look = Look.of(context), colours = look.colours, id = one.id, ran = one.ran, mistake = one.mistake, isMeant = _typed.isMeant(one);
    // What stands there now, with what is known of the text before until there is more.
    final now = Try({...one.json, 'text': _typed.text, 'language': _typed.language}), isEmpty = now.text.trim().isEmpty, weight = weightOf(now);
    final isOld = !isMeant || !(ran?.isCurrent ?? false), small = look.words(size: Fonts.small, line: Fonts.lineSmall), why = one.unknown?.why;
    void run() => isEmpty ? null : unawaited(trying.run(id));

    Widget line(Widget first, List<Widget> acts) => Container(
      constraints: const BoxConstraints(minHeight: Heights.low + 2 * Gaps.s), padding: const EdgeInsets.symmetric(horizontal: Gaps.l, vertical: Gaps.s), alignment: Alignment.centerLeft,
      child: SizedBox(width: double.infinity, child: InLines(gap: Gaps.m, children: [
        Grows(least: 160, child: Align(alignment: Alignment.centerLeft, heightFactor: 1, child: first)),
        Wrap(spacing: Gaps.m, runSpacing: Gaps.s, crossAxisAlignment: WrapCrossAlignment.center, children: acts),
      ])),
    );

    return Semantics(
      container: true, explicitChildNodes: true, label: 'Try $id',
      child: Container(
        width: double.infinity, clipBehavior: Clip.antiAlias, decoration: BoxDecoration(borderRadius: BorderRadius.circular(Shapes.round)),
        foregroundDecoration: BoxDecoration(border: Border.all(color: colours.edge, width: Shapes.line), borderRadius: BorderRadius.circular(Shapes.round)),
        padding: const EdgeInsets.all(Shapes.line),
        child: DefaultTextStyle(style: look.words(size: Fonts.calm), child: Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
          line(
            OneOf(words: 'Written in', isLow: true, all: const [('sql', 'SQL'), ('python', 'Python')], value: now.language, onPick: (language) {
              trying.forgetWish(id);
              _typed.speak(language);
            }),
            [
              if (weight != null) _hinted(why, Text.rich(style: small.copyWith(color: colours.soft), TextSpan(children: [
                TextSpan(text: weight.word, style: TextStyle(color: look.tone(weight.tone))), TextSpan(text: weight.rest),
              ]))),
              if (one.seconds case final seconds?) _Going(since: seconds),
              if (one.isRunning) Button('Stop', isLow: true, onPress: () => unawaited(trying.stop(id)))
              else if (needsClick(Try({...now.json, 'is_known': isMeant}), isOn: runsLight)) Button('Run', kind: 'main', isLow: true, isOff: trying.isSending, onPress: run),
            ],
          ),
          _Write(key: ValueKey((_typed, now.language)), typed: _typed, id: id, focus: _inside, run: run, type: (text) {
            trying.forgetWish(id);
            _typed.type(text);
          }),
          if (_typed.trouble case final trouble?)
            _aside(Message(kind: 'note', isSaid: true, child: Named('Not saved. ${sentence(trouble)}'))),
          if (mistake != null && !isEmpty) _aside(_Pre(wrongWords(mistake), colour: colours.extreme)),
          if (ran != null && !isEmpty) _Gave(id: id, ran: ran, isOld: isOld),
          switch (_open) {
            'delete' => line(const Text('Delete this try? Nobody can bring it back.'), [
              Button('Delete', kind: 'main', isLow: true, isFirst: true, onPress: () => unawaited(trying.remove(id))),
              Button('Keep it', isLow: true, onPress: () => _setOpen(null)),
            ]),
            // Only then is it clear what it gives.
            'step' when now.language != 'sql' && (isOld || ran?.mistake != null) => line(const Text('Run it once first, so that it is clear what the step gives.'), [
              Button('Close', isLow: true, isFirst: true, onPress: _closeStep),
            ]),
            'step' => _MakeStep(one: now, folder: folder, onClose: _closeStep, make: (name) async {
              final why = await trying.makeStep(id, name);
              if (why == null) onStep(name);
              return why;
            }),
            _ => line(DefaultTextStyle(style: small.copyWith(color: colours.soft), child: Named(footOfTry(now, isMeant: isMeant))), [
              if (!isEmpty) Button('Make it a step', isLow: true, onPress: () => _setOpen('step')),
              Button('Delete', isLow: true, kind: 'text', onPress: () => isEmpty ? unawaited(trying.remove(id)) : _setOpen('delete')),
            ]),
          },
        ])),
      ),
    );
  }

  void _closeStep() {
    _setOpen(null);
    _inside.requestFocus();
  }

  static Widget _hinted(String? why, Widget child) => why == null ? child : Hint(words: why, child: child);
  static Widget _aside(Widget child) => Padding(padding: const EdgeInsets.fromLTRB(Gaps.l, Gaps.s, Gaps.l, 0), child: child);
}

/// What a program wrote, as it did.
class _Pre extends StatelessWidget {
  const _Pre(this.text, {this.colour});
  final String text;
  final Color? colour;

  @override
  Widget build(BuildContext context) => Text(asPrinted(text), style: Look.of(context).words(size: Fonts.point, line: 1.55 * Fonts.point, isCode: true, colour: colour));
}

/// After so many seconds, one wants to know that something goes on.
const _long = 1;

class _Going extends StatefulWidget {
  const _Going({required this.since});
  final double since;

  @override
  State<_Going> createState() => _GoingState();
}

class _GoingState extends State<_Going> {
  final _clock = Stopwatch()..start();
  late final Timer _timer = Timer.periodic(const Duration(seconds: 1), (_) => setState(() => _ticks++));
  int _ticks = 0;

  @override
  void initState() {
    super.initState();
    _timer;
  }

  @override
  void dispose() {
    _timer.cancel();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final look = Look.of(context), seconds = (widget.since + max(_ticks.toDouble(), _clock.elapsedMilliseconds / 1000)).floor();
    return seconds < _long ? const SizedBox.shrink() : Text('Running, $seconds s', style: look.words(size: Fonts.small, line: Fonts.lineSmall, colour: look.colours.medium));
  }
}

class _Write extends StatefulWidget {
  const _Write({super.key, required this.typed, required this.id, required this.focus, required this.type, required this.run});
  final Typed typed;
  final int id;
  final FocusNode focus;
  final ValueChanged<String> type;
  final VoidCallback run;

  @override
  State<_Write> createState() => _WriteState();
}

class _WriteState extends State<_Write> {
  Typed get _typed => widget.typed;
  late final String _file = 'Try ${widget.id}.${_typed.language == 'sql' ? 'sql' : 'py'}';

  /// It stays with the try, for the cursor and Ctrl-Z.
  late final CodeLineEditingController _code = switch (_typed.memory) {
    final CodeLineEditingController known when known.file == _file => known, _ => CodeLineEditingController.fromText(_typed.text, file: _file),
  };

  @override
  void initState() {
    super.initState();
    _typed
      ..memory = _code
      ..addListener(_meet);
    _meet();
  }

  /// Nothing happens if this is what was typed.
  void _meet() => _code.meet(_typed.text);

  void _save() => _typed.isGone ? null : unawaited(_typed.flush());

  @override
  void dispose() {
    _typed.removeListener(_meet);
    // Whoever hears of it can be built again only when this is over.
    scheduleMicrotask(_save);
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final well = Look.of(context).colours.well;
    return Container(
      color: well, padding: const EdgeInsets.only(top: Gaps.s),
      child: CodeEditor(controller: _code, focusNode: widget.focus, back: well, isAsTall: true, onChanged: widget.type, onSave: _save, onRun: widget.run),
    );
  }
}

/// What it printed, and what its last line was.
class _Gave extends StatelessWidget {
  const _Gave({required this.id, required this.ran, required this.isOld});
  final int id;
  final Ran ran;
  final bool isOld;

  @override
  Widget build(BuildContext context) {
    final Ran(:printed, :text, :mistake, :hasRows, :pictures) = ran;
    if (printed.isEmpty && (text ?? '').isEmpty && mistake == null && !hasRows && pictures == 0) return const SizedBox.shrink();
    return AnimatedOpacity(
      // Not at once, because with light SQL the new one is there in a moment.
      opacity: isOld ? 0.55 : 1, duration: isOld ? const Duration(milliseconds: 800) : Duration.zero, curve: const Interval(0.75, 1, curve: Curves.ease),
      child: Padding(padding: const EdgeInsets.fromLTRB(Gaps.l, Gaps.s, Gaps.l, 0), child: Column(crossAxisAlignment: CrossAxisAlignment.start, spacing: Gaps.s, children: [
        if (printed.isNotEmpty) _Pre(printed.trimRight()),
        if (text != null) _Pre(text),
        if (hasRows) _Few(id: id, ran: ran),
        for (int i = 1; i <= pictures; i++) _Shot(id: id, ran: ran, number: i),
        if (mistake != null) _Pre(wrongWords(mistake), colour: Look.of(context).colours.extreme),
      ])),
    );
  }
}

/// So many rows show at first, and so many more with each click.
const _first = 10, _more = 100;

class _Few extends StatefulWidget {
  const _Few({required this.id, required this.ran});
  final int id;
  final Ran ran;

  @override
  State<_Few> createState() => _FewState();
}

class _FewState extends State<_Few> {
  Signal? _signal;
  Rows? _table;
  String? _problem;

  @override
  void didChangeDependencies() {
    super.didChangeDependencies();
    Here.of(context);
    if (_signal == null) _begin();
  }

  @override
  void didUpdateWidget(_Few old) {
    super.didUpdateWidget(old);
    if (old.ran.id != widget.ran.id) _begin();
  }

  @override
  void dispose() {
    _signal?.abort();
    super.dispose();
  }

  void _begin() {
    _signal?.abort();
    _signal = Signal();
    unawaited(_read(0, _first));
  }

  Future<void> _read(int from, int most) async {
    final signal = _signal!;
    try {
      final next = Rows(await Here.of(context).readTried(widget.id, from: from, most: most, signal: signal)), table = _table;
      if (signal.isOver) return;
      setState(() {
        _problem = null;
        _table = table == null || from == 0 ? next : table.and(next);
      });
    } on Object catch (error) {
      if (!signal.isOver) setState(() => _problem = wordsOf(error));
    }
  }

  @override
  Widget build(BuildContext context) {
    final table = _table;
    if (_problem case final problem?) return Note(sentence(problem));
    if (table == null) return const SizedBox.shrink();
    final all = widget.ran.rows, there = table.rows.length;
    return Column(crossAxisAlignment: CrossAxisAlignment.start, spacing: Gaps.s, children: [
      TableGrid(table),
      if (table.hasMore) Button(all == null ? 'More rows' : count(all - there, 'more row'), isLow: true, kind: 'text', onPress: () => unawaited(_read(there, _more))),
    ]);
  }
}

class _Shot extends StatelessWidget {
  const _Shot({required this.id, required this.ran, required this.number});
  final int id, number;
  final Ran ran;

  @override
  Widget build(BuildContext context) => Load<Uint8List>(
    what: '$id ${ran.id} $number', load: (server, signal) => server.fetchTried(id, number, signal: signal),
    builder: (_, bytes, problem) {
      if (problem != null) return Note(sentence(problem));
      if (bytes == null) return const SizedBox.shrink();
      final give = givePicture(bytes, what: ('try', id, ran.id, number), name: 'try-$id-$number', about: 'picture $number of try $id');
      return ConstrainedBox(constraints: const BoxConstraints(maxHeight: 420), child: GiveMenu(give: give, child: Photo(bytes, words: 'Picture $number of try $id')));
    },
  );
}

class _MakeStep extends StatefulWidget {
  const _MakeStep({required this.one, required this.folder, required this.make, required this.onClose});
  final Try one;
  final String folder;

  /// Gives why there is no step, or nothing if there is one.
  final Future<String?> Function(String name) make;
  final VoidCallback onClose;

  @override
  State<_MakeStep> createState() => _MakeStepState();
}

class _MakeStepState extends State<_MakeStep> {
  String _name = '';
  String? _why;
  bool _isSending = false;

  Future<void> _send() async {
    if (_name.isEmpty || _isSending) return;
    setState(() => _isSending = true);
    final why = await widget.make(_name);
    if (!mounted) return;
    setState(() {
      _why = why;
      _isSending = false;
    });
  }

  @override
  Widget build(BuildContext context) {
    final look = Look.of(context), reads = readsOf(widget.one).replaceFirst(RegExp('^Reads'), 'Gets');
    return Sends(onSend: _send, onEscape: widget.onClose, child: Padding(
      padding: const EdgeInsets.symmetric(horizontal: Gaps.l, vertical: Gaps.s),
      child: InLines(gap: Gaps.m, children: [
        const Text('Name'),
        SizedBox(width: 200, child: NameField(value: _name, onType: (name) => setState(() => _name = name), isFirst: true)),
        Buttons(children: [
          Button('Add step', kind: 'main', isOff: _name.isEmpty || _isSending, onPress: _send),
          Button('Cancel', onPress: widget.onClose),
        ]),
        DefaultTextStyle(
          style: look.words(size: Fonts.small, line: Fonts.lineSmall, colour: look.colours.soft),
          child: Named('${reads}Its code goes into `${codeFor(_name, widget.one.language, widget.folder)}`.'),
        ),
        if (_why case final why?) Whole(child: Message(kind: 'note', isSaid: true, child: Named(sentence(why)))),
      ]),
    ));
  }
}
