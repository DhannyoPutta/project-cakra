// What a step gets, gives and may do. The same as in the project file, without having to know how
// to write it. Each change is saved when one leaves its field.

import 'dart:convert';
import 'dart:math';

import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';

import '../canvas/cards.dart';
import '../change.dart';
import '../core/door.dart';
import '../core/here.dart';
import '../knobs/knobs.dart';
import '../look/theme.dart';
import '../look/wear.dart';
import '../named.dart';
import '../parts/button.dart';
import '../parts/choice.dart';
import '../parts/field.dart';
import '../parts/hint.dart';
import '../parts/list.dart';
import '../parts/marking.dart';
import '../parts/message.dart';
import '../parts/scrolled.dart';
import '../parts/section.dart';
import '../parts/value.dart';
import '../state.dart';
import 'seen.dart';
import 'setup.dart';

/// Shows another step, with this tab.
typedef OpenStep = void Function(String step, String tab);

/// Sends it, and shows above all why nothing was changed. Gives whether it was.
typedef _Do = Future<bool> Function(Change change);

TextStyle _code(BuildContext context) => Look.of(context).words(size: Fonts.point, line: Fonts.line, isCode: true);

class SetupTab extends StatefulWidget {
  const SetupTab({super.key, required this.step, required this.state, required this.send, required this.turn, required this.open});
  final Seen step;
  final Project state;

  /// Gives why nothing was changed, or nothing if it was.
  final Future<String?> Function(Change change) send;
  final Turn turn;
  final OpenStep open;

  @override
  State<SetupTab> createState() => _SetupTabState();
}

class _SetupTabState extends State<SetupTab> {
  String? _why;

  Future<bool> _act(Change change) async {
    final why = await widget.send(change);
    if (mounted) setState(() => _why = why);
    return why == null;
  }

  @override
  Widget build(BuildContext context) {
    final SetupTab(:step, :state, :turn, :open) = widget;
    final Setup(:settings, :may, :knobs) = step.setup;
    final isData = step.kind == 'data', why = _why;
    return Scrolled.one(about: 'Setup of ${step.name}', DefaultTextStyle(
      style: Look.of(context).words(size: Fonts.calm, line: Fonts.line),
      child: Column(crossAxisAlignment: CrossAxisAlignment.stretch, spacing: Gaps.s, children: [
        if (why != null) Message(kind: 'note', isSaid: true, child: Text('Not changed. ${sentence(why)}')),
        if (isData)
          NamedRow(words: 'File', children: [
            _Text(words: 'Where the data is', value: step.file ?? '', isLong: true, send: (data) => _act(Change.locate(step.name, data))),
          ])
        else ...[
          _Gets(step: step, state: state, act: _act),
          _Gives(step: step, act: _act),
          if (settings != null) _Settings(step: step.name, settings: settings, knobs: knobs, turn: turn, act: _act),
          if (may != null) _MayRow(step: step.name, may: may, act: _act),
        ],
        _Whole(step: step, state: state, isData: isData, act: _act, show: open),
      ]),
    ));
  }
}

/// Fields and words that stay together in a line.
class _One extends StatelessWidget {
  const _One({super.key, required this.children});
  final List<Widget> children;

  @override
  Widget build(BuildContext context) => Wrap(spacing: Gaps.s, runSpacing: Gaps.xs, crossAxisAlignment: WrapCrossAlignment.center, children: children);
}

class _Remove extends StatelessWidget {
  const _Remove(this.words, this.onPress);
  final String words;
  final VoidCallback onPress;

  @override
  Widget build(BuildContext context) => SignButton(words: words, sign: Signs.close, isLow: true, onPress: onPress);
}

String _nameOf(String step, String result) => jsonEncode([step, result]);
From _fromIn(String name) {
  final [step as String, result as String] = jsonDecode(name) as List;
  return (step: step, result: result);
}

class _Gets extends StatelessWidget {
  const _Gets({required this.step, required this.state, required this.act});
  final Seen step;
  final Project state;
  final _Do act;

  @override
  Widget build(BuildContext context) {
    final tables = [for (final one in sourcesOf(state, step.name)) if (!one.isAnswer) Choice(_nameOf(one.step, one.result), words: one.words)];
    final free = freeFor(state, step.name), code = _code(context);
    Widget one(Input input) {
      final Input(:name, :from, :result) = input;
      final source = (step: from, result: result), own = _nameOf(from, result);
      // One that comes from the first of several that ran is only changed in the file.
      final isOnly = step.inputs.where((one) => one.name == name).length == 1;
      final known = tables.where((one) => one.value == own).firstOrNull, words = known?.words ?? from;
      Future<bool> change(String name, From from) => act(Change.input(step.name, input: input.name, name: name, from: from));
      return _One(key: ValueKey('$name $own'), children: [
        isOnly ? _Text(words: 'Name of the input', value: name, send: (next) => change(next, source)) : Text(name, style: code),
        const Text('from'),
        isOnly
            ? _Choose(
                words: 'Where $name comes from', value: own, all: [if (known == null) Choice(own, words: words), ...tables],
                send: (next) => change(name, _fromIn(next)),
              )
            : Text(words, style: code),
        _Remove('Remove $name', () => act(Change.disconnect(step.name, input: name, from: source))),
      ]);
    }

    return NamedRow(words: 'Gets', children: [
      for (final input in step.inputs) one(input),
      for (final (:from, :answer) in waitsOf(state, step.name))
        _One(key: ValueKey('after $from $answer'), children: [
          Text(answer == null ? 'after' : 'when'), Text(from, style: code), if (answer != null) Text('says $answer'),
          _Remove('Do not wait for $from', () => act(Change.disconnect(step.name, input: null, from: (step: from, result: answer)))),
        ]),
      PickList(
        words: 'Add an input', hint: '+ add', kind: 'text', value: '',
        all: free.isEmpty
            ? const [Choice('', words: 'Nothing else can lead into it', isOff: true)]
            : [for (final one in free) Choice(_nameOf(one.step, one.result), words: one.words)],
        onPick: (source) => act(Change.connect(step.name, _fromIn(source))),
      ),
    ]);
  }
}

class _Gives extends StatefulWidget {
  const _Gives({required this.step, required this.act});
  final Seen step;
  final _Do act;

  @override
  State<_Gives> createState() => _GivesState();
}

class _GivesState extends State<_Gives> {
  var _kind = 'csv';

  static List<Choice> _typesFor({required bool isSql, String? now}) =>
      [for (final (type, words) in typesFor(isSql: isSql, now: now)) Choice(type, words: words)];

  @override
  Widget build(BuildContext context) {
    final _Gives(:step, :act) = widget;
    final isSql = step.setup.settings == null;
    Future<bool> give(String? result, String name, String kind) => act(Change.give(step.name, result: result, name: name, kind: kind));
    return NamedRow(words: 'Gives', children: [
      for (final Result(:name, :type) in step.results)
        _One(key: ValueKey(name), children: [
          if (!isSql) _Text(words: 'Name of the result', value: name, send: (next) => give(name, next, type)),
          _Choose(words: 'What $name is', value: type, all: _typesFor(isSql: isSql, now: type), send: (next) => give(name, name, next)),
          if (step.results.length > 1) _Remove('Remove $name', () => act(Change.giveNot(step.name, name))),
        ]),
      if (!isSql)
        _Adding(words: 'Add a result', onOpen: () => _kind = 'csv', fields: (done) => [
          PickList(words: 'What it is', isCode: true, value: _kind, all: _typesFor(isSql: false), onPick: (kind) => setState(() => _kind = kind)),
          _New(words: 'Name of the new result', hint: 'name', send: (name) => give(null, name, _kind), onDone: done),
        ]),
    ]);
  }
}

class _Settings extends StatelessWidget {
  const _Settings({required this.step, required this.settings, required this.knobs, required this.turn, required this.act});
  final String step;
  final List<Setting> settings;
  final List<Knob> knobs;
  final Turn turn;
  final _Do act;

  @override
  Widget build(BuildContext context) {
    final code = _code(context);
    Future<bool> set(String? setting, String name, String? value) => act(Change.set(step, setting: setting, name: name, value: value));
    // Those that the code names have the name that is there, and cannot be taken away.
    final named = [for (final knob in knobs) if (!knob.isExtra) knob];
    final own = [for (final one in settings) if (!named.any((knob) => knob.name == one.name)) one];
    final back = [for (final knob in named) if (knob.isSet && knob.canGoBack) knob.name];
    return NamedRow(words: 'Settings', children: [
      for (final knob in named)
        Hint(key: ValueKey('knob ${knob.name}'), words: hintOf(knob), child: _One(children: [
          Text(knob.name, style: code), Value(knob: knob, width: widthOfKnob(knob), turn: (value) => turn(step, knob.name, value)),
        ])),
      for (final Setting(:name, :value) in own)
        _One(key: ValueKey(name), children: [
          _Text(words: 'Name of the setting', value: name, send: (next) => set(name, next, null)),
          const Text('='),
          _Text(words: 'Value of $name', value: value, canBeEmpty: true, send: (next) => set(name, name, next)),
          _Remove('Remove $name', () => act(Change.unset(step, name))),
        ]),
      _Adding(words: 'Add a setting', fields: (done) => [
        _New(words: 'The new setting, such as days = 7', hint: 'days = 7', onDone: done, send: (text) {
          final (:name, :value) = settingIn(text);
          return set(null, name, value);
        }),
      ]),
      if (back.isNotEmpty) Button('Put all back to what the code says', kind: 'text', onPress: () {
        for (final name in back) {
          turn(step, name, null);
        }
      }),
    ]);
  }
}

class _MayRow extends StatelessWidget {
  const _MayRow({required this.step, required this.may, required this.act});
  final String step;
  final May may;
  final _Do act;

  @override
  Widget build(BuildContext context) {
    final May(:network, :gpu, :paths, :everything) = may;
    _Check box(String what, String words, bool isOn) => _Check(words, isOn: isOn, send: (isOn) => act(Change.may(step, what, isOn: isOn)));
    return NamedRow(words: 'May', children: [
      box('network', 'use the network', network), box('gpu', 'use the graphics card', gpu),
      if (paths.isNotEmpty) Text.rich(TextSpan(children: [const TextSpan(text: 'read '), TextSpan(text: paths.join(', '), style: _code(context))])),
      if (everything) Text('do everything on this computer', style: TextStyle(color: Look.of(context).colours.note)),
    ]);
  }
}

class _Whole extends StatefulWidget {
  const _Whole({required this.step, required this.state, required this.isData, required this.act, required this.show});
  final Seen step;
  final Project state;
  final bool isData;
  final _Do act;
  final OpenStep show;

  @override
  State<_Whole> createState() => _WholeState();
}

class _WholeState extends State<_Whole> {
  /// `rename`, `delete` or `file`.
  String? _open;

  void _show(String? one) => mounted ? setState(() => _open = one) : null;

  @override
  Widget build(BuildContext context) {
    final _Whole(:step, :state, :isData, :act, :show) = widget;
    final what = isData ? 'data' : 'step', name = step.name, file = step.file;
    Button toggle(String one, String words) =>
        Button(words, kind: 'text', isNamed: one == 'file', isOpen: _open == one, onPress: () => _show(_open == one ? null : one));
    final readers = readersOf(state.wires, name), first = toOpen(state, readers);
    return Column(crossAxisAlignment: CrossAxisAlignment.stretch, spacing: Gaps.s, children: [
      NamedRow(words: '', children: [toggle('rename', 'Rename'), toggle('delete', 'Delete $what'), toggle('file', 'Show in `cakrawala.toml`')]),
      if (_open == 'rename')
        NamedRow(words: 'New name', children: [
          _New(words: 'New name', first: name, onDone: () => _show(null), send: (next) => act(Change.rename(name, next))),
        ])
      // Instead of a question that would be refused.
      else if (_open == 'delete' && readers.isNotEmpty)
        NamedRow(words: '', children: [
          Named(beforeDeleting(name, readers)), if (first != null) Button('Open the code of $first', onPress: () => show(first, 'Code')),
        ])
      else if (_open == 'delete')
        NamedRow(words: '', children: [
          Named('Delete `$name` from the project?${file == null ? '' : ' `$file` stays where it is.'}'),
          Button('Delete $what', kind: 'main', isFirst: true, onPress: () {
            _show(null);
            act(Change.delete(name));
          }),
          Button('Keep it', onPress: () => _show(null)),
        ])
      else if (_open == 'file')
        _Lines(step: step),
    ]);
  }
}

/// The part of the project file about this step.
class _Lines extends StatelessWidget {
  const _Lines({required this.step});
  final Seen step;

  @override
  Widget build(BuildContext context) => Load<Json>(
    what: (step.name, step.timesOfCode), load: (server, signal) => server.read(step.name, 'section', signal: signal),
    builder: (context, value, problem) {
      if (problem != null) return Marking(child: Note(sentence(problem)));
      if (value == null) return const SizedBox.shrink();
      final look = Look.of(context), colours = look.colours;
      return Container(
        padding: const EdgeInsets.symmetric(horizontal: Gaps.m, vertical: Gaps.s),
        decoration: BoxDecoration(color: colours.well, borderRadius: BorderRadius.circular(Shapes.roundWell)),
        child: Marking(child: Column(crossAxisAlignment: CrossAxisAlignment.start, spacing: Gaps.xs, children: [
          Text('${value['file']}:${value['line']}', style: look.words(size: Fonts.point, colour: colours.soft, isCode: true)), Printed(value['text']),
        ])),
      );
    },
  );
}

/// A text that is saved with Enter, or when one goes somewhere else.
class _Text extends StatefulWidget {
  const _Text({required this.words, required this.value, required this.send, this.isLong = false, this.canBeEmpty = false});
  final String words, value;
  final bool isLong, canBeEmpty;
  final Future<bool> Function(String text) send;

  @override
  State<_Text> createState() => _TextState();
}

class _TextState extends State<_Text> {
  late final _draft = TextDraft(widget.value, canBeEmpty: widget.canBeEmpty);

  @override
  void didUpdateWidget(_Text old) {
    super.didUpdateWidget(old);
    _draft.value = widget.value;
  }

  Future<void> _commit() async {
    final done = _draft.commit(widget.send);
    if (mounted) setState(() {});
    await done;
    if (mounted) setState(() {});
  }

  @override
  Widget build(BuildContext context) => TextField(
    words: widget.words, isCode: true, isWrong: _draft.isWrong, value: _draft.shown, letters: widget.isLong ? 40 : max(3, _draft.shown.length),
    onType: (text) => setState(() => _draft.type(text)), onLeave: _commit, onEnter: _commit, onEscape: () => setState(_draft.drop),
  );
}

/// For something that is not there yet. It is only sent with Enter.
class _New extends StatefulWidget {
  const _New({required this.words, required this.send, required this.onDone, this.hint, this.first = ''});
  final String words, first;
  final String? hint;
  final Future<bool> Function(String text) send;
  final VoidCallback onDone;

  @override
  State<_New> createState() => _NewState();
}

class _NewState extends State<_New> {
  late var _text = widget.first;
  var _isWrong = false;

  Future<void> _send() async {
    if (_text.trim().isEmpty) return;
    final isDone = await widget.send(_text.trim());
    if (!mounted) return;
    if (isDone) return widget.onDone();
    setState(() => _isWrong = true);
  }

  @override
  Widget build(BuildContext context) => TextField(
    words: widget.words, isCode: true, isWrong: _isWrong, hint: widget.hint, value: _text, letters: max(12, _text.length), isFirst: true, isPicked: true,
    onType: (text) => setState(() => _text = text), onEnter: _send,
  );
}

class _Adding extends StatefulWidget {
  const _Adding({required this.words, required this.fields, this.onOpen});
  final String words;
  final VoidCallback? onOpen;
  final List<Widget> Function(VoidCallback done) fields;

  @override
  State<_Adding> createState() => _AddingState();
}

class _AddingState extends State<_Adding> {
  var _isOpen = false;

  void _show(bool isOpen) {
    if (isOpen) widget.onOpen?.call();
    if (mounted) setState(() => _isOpen = isOpen);
  }

  KeyEventResult _onKey(FocusNode _, KeyEvent event) {
    if (event is! KeyDownEvent || event.logicalKey != LogicalKeyboardKey.escape) return KeyEventResult.ignored;
    _show(false);
    return KeyEventResult.handled;
  }

  @override
  Widget build(BuildContext context) {
    if (!_isOpen) return Button('+ add', kind: 'text', about: widget.words, onPress: () => _show(true));
    final look = Look.of(context);
    return Focus(canRequestFocus: false, skipTraversal: true, onKeyEvent: _onKey, child: _One(children: [
      ...widget.fields(() => _show(false)), Text('Enter adds it', style: look.words(size: Fonts.point, colour: look.colours.soft)),
    ]));
  }
}

class _Choose extends StatefulWidget {
  const _Choose({required this.words, required this.value, required this.all, required this.send});
  final String words, value;
  final List<Choice> all;
  final Future<bool> Function(String value) send;

  @override
  State<_Choose> createState() => _ChooseState();
}

class _ChooseState extends State<_Choose> {
  late final _draft = Draft(widget.value);

  @override
  void didUpdateWidget(_Choose old) {
    super.didUpdateWidget(old);
    _draft.value = widget.value;
  }

  Future<void> _pick(String value) async {
    final done = _draft.pick(value, widget.send);
    setState(() {});
    await done;
    if (mounted) setState(() {});
  }

  @override
  Widget build(BuildContext context) => PickList(words: widget.words, isCode: true, value: _draft.shown, all: widget.all, onPick: _pick);
}

class _Check extends StatefulWidget {
  const _Check(this.words, {required this.isOn, required this.send});
  final String words;
  final bool isOn;
  final Future<bool> Function(bool isOn) send;

  @override
  State<_Check> createState() => _CheckState();
}

class _CheckState extends State<_Check> {
  late final _draft = Draft(widget.isOn);

  @override
  void didUpdateWidget(_Check old) {
    super.didUpdateWidget(old);
    _draft.value = widget.isOn;
  }

  Future<void> _turn(bool isOn) async {
    final done = _draft.pick(isOn, widget.send);
    setState(() {});
    await done;
    if (mounted) setState(() {});
  }

  @override
  Widget build(BuildContext context) => Tick(widget.words, isOn: _draft.shown, onTurn: _turn);
}
