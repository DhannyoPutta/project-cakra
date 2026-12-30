// What has to be answered before something runs, in place of the largest area. It shows everything
// that a project wants to do, as plain text, and says yes to nothing by itself.

import 'package:flutter/widgets.dart';

import 'look/theme.dart';
import 'look/wear.dart';
import 'parts/button.dart';
import 'parts/message.dart';
import 'parts/question.dart';
import 'pieces.dart';
import 'runs.dart';
import 'scratch/trying.dart';
import 'state.dart';

class Asking extends StatelessWidget {
  const Asking({
    super.key, required this.open, required this.onAllow, required this.onAnswer, required this.onLeave, this.isSending = false, this.onNowhere,
  });

  /// About a run of the project. Only while `runs.open` is something.
  Asking.ofRun(Runs runs, {super.key, this.onNowhere})
    : open = runs.open!, isSending = runs.isSending, onAllow = runs.allow,
          onAnswer = ((key, withThem) => runs.answer(key, withThem: withThem)), onLeave = runs.close;

  /// About a try in the scratchpad. Only while `trying.open` is something.
  Asking.ofTry(Trying trying, {super.key, this.onNowhere})
    : open = _openOf(trying.open!), isSending = trying.isSending, onAllow = trying.allow,
          onAnswer = ((key, withIt) => trying.answer(key, withIt: withIt)), onLeave = trying.close;

  final Open open;

  /// An answer is still on its way.
  final bool isSending;

  /// The yes to the first question. It gets the key of the one that was drawn, as below, because
  /// another one can be there already.
  final ValueChanged<String> onAllow;

  /// The answer about heavy steps: with them, or only the rest.
  final void Function(String key, bool withThem) onAnswer;

  /// Closes it, also with Escape. Nothing runs.
  final VoidCallback onLeave;

  /// As in `Question`.
  final VoidCallback? onNowhere;

  static Open _openOf(Asked asked) => switch (asked.question) {
    final question? => FirstOpen(question, asked.hasChanged ? 'answered' : null),
    null => HeavyOpen(asked.asks!),
  };

  void _do(String what) => switch (what) {
    'allow' => onAllow(open.key),
    'all' => onAnswer(open.key, true),
    'rest' => onAnswer(open.key, false),
    _ => onLeave(),
  };

  @override
  Widget build(BuildContext context) {
    final open = this.open, look = Look.of(context);
    Widget lines(String text) => Text(text, style: look.words(size: Fonts.point, line: 1.55 * Fonts.point, isCode: true));
    return Question(
      about: open is TroubleOpen ? 'It did not start' : 'A question before it runs', isLong: true, what: open.key, onLeave: onLeave, onNowhere: onNowhere,
      acts: [
        // Another question has other buttons, or a click could be meant for the one before.
        Ready(key: ValueKey(open.key), what: open.key, builder: (context, isReady) => Buttons(children: [
          for (final (:words, :does, :isMain) in answersTo(open))
            Button(words, kind: isMain ? 'main' : 'plain', isOff: isSending || !isReady, onPress: () => _do(does)),
        ])),
      ],
      children: switch (open) {
        FirstOpen(:final question, :final changed) => [
          if (changed != null) Message(kind: 'note', child: Text(changedWords(changed))),
          _Wants(question),
        ],
        HeavyOpen(:final asks) => [lines(asks.text)],
        TroubleOpen(:final text) => [lines(text)],
      },
    );
  }
}

/// What the project wants to do, a row for each.
class _Wants extends StatelessWidget {
  const _Wants(this.question);
  final FirstQuestion question;

  @override
  Widget build(BuildContext context) {
    final look = Look.of(context), colours = look.colours, meanings = meaningsIn(question);
    final code = look.words(size: Fonts.point, line: Fonts.line, isCode: true), small = look.words(size: Fonts.small, line: Fonts.line, colour: colours.soft);
    Color colourOf(String kind) => switch (kind) { 'command' => colours.command, 'option' => colours.option, _ => colours.text };
    return Padding(
      padding: const EdgeInsets.only(right: Gaps.m),
      child: Column(crossAxisAlignment: CrossAxisAlignment.stretch, mainAxisSize: MainAxisSize.min, spacing: Gaps.m, children: [
        Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
          Text.rich(apartSpan(question.folder), style: code.copyWith(color: colours.soft)),
          Text.rich(TextSpan(children: [
            apartSpan(question.name, const TextStyle(fontWeight: Fonts.strong)), const TextSpan(text: ' wants to do this on your computer:'),
          ])),
        ]),
        WantRows(question.rows),
        if (meanings.isNotEmpty)
          Wrap(spacing: Gaps.l, runSpacing: Gaps.xs, children: [
            for (final (:kind, :word, :means) in meanings)
              Text.rich(TextSpan(style: small, children: [
                TextSpan(text: word, style: code.copyWith(color: colourOf(kind), fontWeight: kind == 'command' ? Fonts.strong : null)),
                TextSpan(text: ' $means'),
              ])),
          ]),
        Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [for (final line in question.rest) Pieces(line)]),
      ]),
    );
  }
}

/// Each thing that a project wants to do: the step, what is started, and what to know about it.
class WantRows extends StatelessWidget {
  const WantRows(this.rows, {super.key});
  final List<QuestionRow> rows;

  /// With less room, what to know about it stands below the rest.
  static const _narrow = 608.0;

  @override
  Widget build(BuildContext context) {
    final look = Look.of(context), code = look.words(size: Fonts.point, line: Fonts.line, isCode: true), rows = this.rows;
    final soft = look.words(size: Fonts.calm, line: Fonts.line, colour: look.colours.soft);
    final edge = BorderSide(color: look.colours.edge, width: Shapes.line);
    Widget below(List<Widget> all) => Column(crossAxisAlignment: CrossAxisAlignment.start, mainAxisSize: MainAxisSize.min, children: all);
    return DefaultTextStyle(style: look.words(size: Fonts.calm, line: Fonts.line), child: LayoutBuilder(builder: (context, room) {
      final isNarrow = room.maxWidth <= _narrow;
      TableRow rowOf(int i, QuestionRow row) {
        final isLast = i == rows.length - 1;
        Widget cell(Widget child, {bool isFirst = false}) => Padding(
          padding: EdgeInsets.fromLTRB(isFirst ? 0 : Gaps.l, Gaps.s + Shapes.line, 0, Gaps.s + (isLast ? Shapes.line : 0)), child: child,
        );
        final what = [
          Pieces(row.words, between: row.isCommand ? ' ' : '', style: row.isCommand ? code : null),
          for (final line in row.below) Text.rich(apartSpan(line), style: soft),
        ];
        final notes = [for (final note in row.notes) Pieces(note)];
        return TableRow(
          decoration: BoxDecoration(border: Border(top: edge, bottom: isLast ? edge : BorderSide.none)),
          children: [
            cell(Text.rich(apartSpan(row.step), style: const TextStyle(fontWeight: Fonts.strong)), isFirst: true),
            cell(below([...what, if (isNarrow) ...notes])),
            if (!isNarrow) cell(below(notes)),
          ],
        );
      }

      return Table(
        columnWidths: isNarrow
            ? const {0: _FitWidth(0.35, 0), 1: FlexColumnWidth()}
            : const {0: _FitWidth(0.3, 0), 1: FlexColumnWidth(), 2: _FitWidth(0.45, Gaps.l)},
        children: [for (final (i, row) in rows.indexed) rowOf(i, row)],
      );
    }));
  }
}

/// As wide as its words, and at most this share of the table. `gap` comes on top.
class _FitWidth extends IntrinsicColumnWidth {
  const _FitWidth(this.share, this.gap);
  final double share, gap;

  @override
  double minIntrinsicWidth(Iterable<RenderBox> cells, double containerWidth) => maxIntrinsicWidth(cells, containerWidth);

  @override
  double maxIntrinsicWidth(Iterable<RenderBox> cells, double containerWidth) =>
      super.maxIntrinsicWidth(cells, containerWidth).clamp(0, containerWidth * share + gap);
}
