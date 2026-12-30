// What the forms of a card have in common: a name with its fields, and choosing tables and columns
// of the project.

import 'dart:convert';

import 'package:flutter/widgets.dart' hide Column;

import '../core/here.dart';
import '../look/theme.dart';
import '../look/wear.dart';
import '../parts/field.dart';
import '../parts/flow.dart';
import '../parts/list.dart';
import '../state.dart';
import 'views.dart';

/// A name with its fields. `Grows` and `Whole` say which of them take the room that is left.
class FormRow extends StatelessWidget {
  const FormRow(this.words, {super.key, required this.children});
  final String words;
  final List<Widget> children;

  @override
  Widget build(BuildContext context) {
    final look = Look.of(context);
    return Row(crossAxisAlignment: CrossAxisAlignment.start, children: [
      // On one line with the fields beside it, also where these need several rows.
      SizedBox(width: 104, child: Text(words, style: look.words(size: Fonts.calm, line: Heights.row, colour: look.colours.soft))),
      Expanded(child: ConstrainedBox(constraints: const BoxConstraints(minHeight: Heights.row), child: InLines(children: children))),
    ]);
  }
}

/// What was chosen stays, also if it is not there now.
class Select extends StatelessWidget {
  const Select({super.key, required this.words, required this.value, required this.all, required this.onPick, this.none});
  final String words;
  final String? value;
  final List<String> all;

  /// What stands there if nothing is chosen. Without it, something has to be.
  final String? none;
  final ValueChanged<String?> onPick;

  @override
  Widget build(BuildContext context) => PickList(
    isCode: true, words: words, value: value ?? '', onPick: (one) => onPick(one.isEmpty ? null : one),
    all: [
      if (none != null) Choice('', words: none),
      if (value case final value? when value.isNotEmpty && !all.contains(value)) Choice(value),
      for (final one in all) Choice(one),
    ],
  );
}

/// Before the first run nobody knows the columns, and one can type the name.
class ColumnOf extends StatelessWidget {
  const ColumnOf({super.key, required this.words, required this.value, required this.known, required this.onPick, this.none, this.isOfNumbers = false});
  final String words;
  final String? value;
  final List<Column>? known;
  final String? none;

  /// Only those with numbers.
  final bool isOfNumbers;
  final ValueChanged<String?> onPick;

  @override
  Widget build(BuildContext context) => switch (known) {
    null => TextField(isCode: true, width: 96, words: words, hint: none ?? 'column', value: value ?? '', onType: (name) => onPick(name.isEmpty ? null : name)),
    final known => Select(words: words, value: value, none: none, all: [for (final one in known) if (!isOfNumbers || isNumber(one)) one.name], onPick: onPick),
  };
}

typedef _Known = ({String from, List<Column> columns});

/// Gives the columns of a table. Nothing as long as nobody knows them.
class ColumnsIn extends StatelessWidget {
  const ColumnsIn(this.from, {super.key, required this.state, required this.builder});
  final String from;
  final Project state;
  final Widget Function(BuildContext context, List<Column>? known) builder;

  @override
  Widget build(BuildContext context) {
    final source = sourceOf(from, state.steps ?? const []), isKnown = source != null && isThere(source);
    return Load<_Known?>(
      what: jsonEncode([from, isKnown ? versionOf(source.step, state.looks) : null]),
      load: (server, signal) async {
        if (!isKnown) return null;
        final (:step, :result) = source;
        final rows = await server.read(step.name, 'rows', about: {'most': 1, 'result': result}, signal: signal);
        return (from: from, columns: [for (final column in rows['columns'] as List) (name: column['name'] as String, type: column['type'] as String)]);
      },
      builder: (context, value, _) => builder(context, value?.from == from ? value!.columns : null),
    );
  }
}

/// The same, and calls `fill` when they are known, or when `what` is another one.
class FillsColumns extends StatefulWidget {
  const FillsColumns(this.from, {super.key, required this.state, required this.what, required this.fill, required this.builder});
  final String from;
  final Project state;
  final String what;

  /// Gets whether somebody chose another table since then.
  final void Function(List<Column> columns, {required bool isOther}) fill;

  /// Whoever builds it calls `isOtherNow` when somebody chooses another table.
  final Widget Function(BuildContext context, List<Column>? known, VoidCallback isOtherNow) builder;

  @override
  State<FillsColumns> createState() => _FillsColumnsState();
}

class _FillsColumnsState extends State<FillsColumns> {
  bool _isOther = false;
  List<Column>? _known;
  String? _what;

  void _look(List<Column>? known) {
    if (identical(known, _known) && widget.what == _what) return;
    _known = known;
    _what = widget.what;
    if (known == null) return;
    // It changes the form that is built now.
    WidgetsBinding.instance.addPostFrameCallback((_) {
      if (!mounted || !identical(known, _known)) return;
      widget.fill(known, isOther: _isOther);
      _isOther = false;
    });
  }

  @override
  Widget build(BuildContext context) => ColumnsIn(widget.from, state: widget.state, builder: (context, known) {
    _look(known);
    return widget.builder(context, known, () => _isOther = true);
  });
}
