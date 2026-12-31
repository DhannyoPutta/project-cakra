// The small menus on the board: for a new step, for new data, and for which answer of a choice
// lets a step run.

import 'package:flutter/widgets.dart';

import '../core/here.dart';
import '../look/theme.dart';
import '../look/wear.dart';
import '../named.dart';
import '../parts/button.dart';
import '../parts/choice.dart';
import '../parts/field.dart';
import '../parts/message.dart';
import '../parts/section.dart';
import 'pull.dart';

const _kinds = [('sql', 'SQL'), ('python', 'Python'), ('program', 'Program')];
const _answers = [('yes', 'yes'), ('no', 'no')];

/// Asks for a new step. `from` is what feeds it, if anything does.
class NewStep extends StatefulWidget {
  const NewStep({super.key, required this.from, required this.isAnswer, required this.codeFor, required this.onAdd});
  final Start? from;

  /// Whether that is a choice. Then its answer decides whether the new step runs.
  final bool isAnswer;

  /// Where the code of a step with this name goes. `kind` is `sql`, `python` or `program`.
  final String Function(String name, String kind) codeFor;

  /// Gives why it was refused, or nothing.
  final Future<String?> Function({required String name, required String kind, required Start? from}) onAdd;

  @override
  State<NewStep> createState() => _NewStepState();
}

class _NewStepState extends State<NewStep> {
  String _name = '', _kind = 'sql', _answer = 'yes';

  @override
  Widget build(BuildContext context) {
    final NewStep(:from, :isAnswer, :codeFor, :onAdd) = widget;
    final source = from == null ? null : (step: from.step, result: isAnswer ? _answer : from.result);
    final gets = from == null || isAnswer ? '' : 'Gets `${from.step}`. ';
    return _Ask(
      words: 'Add step', isReady: () => _name.isNotEmpty, send: () => onAdd(name: _name, kind: _kind, from: source),
      builder: (context, send) => [
        NamedRow(words: 'Name', children: [NameField(value: _name, onType: (name) => setState(() => _name = name), isFirst: true, onEnter: send)]),
        OneOf(words: 'What it is written in', all: _kinds, value: _kind, onPick: (kind) => setState(() => _kind = kind), onEnter: send),
        if (from != null && isAnswer)
          _Answer(words: 'Runs when `${from.step}` says', value: _answer, onPick: (answer) => setState(() => _answer = answer), onEnter: send),
        _Small('${gets}Its code goes into `${codeFor(_name, _kind)}`.'),
      ],
    );
  }
}

class NewData extends StatefulWidget {
  const NewData({super.key, required this.nameFor, required this.onAdd});

  /// A name for data, from the name of its file.
  final String Function(String file) nameFor;
  final Future<String?> Function({required String name, required String data}) onAdd;

  @override
  State<NewData> createState() => _NewDataState();
}

class _NewDataState extends State<NewData> {
  String _data = '';
  String? _typed;
  String get _name => _typed ?? widget.nameFor(_data);

  @override
  Widget build(BuildContext context) {
    return Load(
      what: 'files', load: (server, _) => server.dataFiles(),
      builder: (context, files, _) => _Ask(
        words: 'Add data', isReady: () => _name.isNotEmpty && _data.trim().isNotEmpty, send: () => widget.onAdd(name: _name, data: _data),
        builder: (context, send) => [
          NamedRow(words: 'File', children: [
            TextField(words: 'File', isCode: true, isFirst: true, offers: files ?? const [], value: _data, onType: (data) => setState(() => _data = data), onEnter: send),
          ]),
          NamedRow(words: 'Name', children: [NameField(value: _name, onType: (name) => setState(() => _typed = name), onEnter: send)]),
          const _Small('A file in the project folder, or a web address of a csv or parquet file.'),
        ],
      ),
    );
  }
}

/// Asks with which answer of `from` the step `to` runs.
class When extends StatefulWidget {
  const When({super.key, required this.from, required this.to, required this.onPick});
  final String from, to;
  final Future<String?> Function(String answer) onPick;

  @override
  State<When> createState() => _WhenState();
}

class _WhenState extends State<When> {
  String _answer = 'yes';

  @override
  Widget build(BuildContext context) => _Ask(
    words: 'Connect', isReady: () => true, send: () => widget.onPick(_answer),
    builder: (context, send) => [
      _Answer(words: '`${widget.to}` runs when `${widget.from}` says', value: _answer, onPick: (answer) => setState(() => _answer = answer), isFirst: true, onEnter: send),
    ],
  );
}

/// The fields of a menu, why it was refused, and the button that sends it.
class _Ask extends StatefulWidget {
  const _Ask({required this.words, required this.isReady, required this.send, required this.builder});
  final String words;

  /// Asked anew by Enter, which can come before the last letters are drawn.
  final bool Function() isReady;
  final Future<String?> Function() send;
  final List<Widget> Function(BuildContext context, VoidCallback send) builder;

  @override
  State<_Ask> createState() => _AskState();
}

class _AskState extends State<_Ask> {
  String? _why;
  bool _isSending = false;

  Future<void> _send() async {
    if (!widget.isReady() || _isSending) return;
    setState(() => _isSending = true);
    final why = await widget.send();
    if (!mounted) return;
    setState(() {
      _why = why;
      _isSending = false;
    });
  }

  @override
  Widget build(BuildContext context) => Column(crossAxisAlignment: CrossAxisAlignment.start, mainAxisSize: MainAxisSize.min, spacing: Gaps.m, children: [
    ...widget.builder(context, _send),
    if (_why case final why?) Message(kind: 'note', isSaid: true, child: Named(RegExp(r'[.!?]$').hasMatch(why) ? why : '$why.')),
    Button(widget.words, kind: 'main', isOff: !widget.isReady() || _isSending, onPress: _send),
  ]);
}

/// A question with its answers beside it.
class _Answer extends StatelessWidget {
  const _Answer({required this.words, required this.value, required this.onPick, required this.onEnter, this.isFirst = false});
  final String words, value;
  final ValueChanged<String> onPick;
  final VoidCallback onEnter;
  final bool isFirst;

  @override
  Widget build(BuildContext context) => LayoutBuilder(builder: (context, room) => Row(spacing: Gaps.m, children: [
    ConstrainedBox(constraints: BoxConstraints(maxWidth: 0.6 * room.maxWidth), child: Named(words)),
    OneOf(words: 'The answer', all: _answers, value: value, onPick: onPick, onEnter: onEnter, isFirst: isFirst),
  ]));
}

class _Small extends StatelessWidget {
  const _Small(this.words);
  final String words;

  @override
  Widget build(BuildContext context) {
    final look = Look.of(context);
    return DefaultTextStyle(style: look.words(size: Fonts.small, colour: look.colours.soft), child: Named(words));
  }
}

/// The name of a step. What cannot be in one is changed while it is typed, so that nobody has to
/// read a rule.
class NameField extends StatelessWidget {
  const NameField({super.key, required this.value, required this.onType, this.isFirst = false, this.onEnter});
  final String value;
  final ValueChanged<String> onType;
  final bool isFirst;
  final VoidCallback? onEnter;

  static String _made(String name) => name.toLowerCase().replaceAll(RegExp('[^a-z0-9_]'), '_').replaceFirst(RegExp('^[^a-z]+'), '');

  @override
  Widget build(BuildContext context) => TextField(
    words: 'Name', isCode: true, isFirst: isFirst, value: value, onEnter: onEnter, make: _made, onType: (name) => onType(_made(name)),
  );
}
