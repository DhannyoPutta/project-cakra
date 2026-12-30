// The top of a project: how heavy it is, and why (D14).

import 'dart:math';

import 'package:flutter/widgets.dart';

import 'look/theme.dart';
import 'look/wear.dart';
import 'named.dart';
import 'parts/hint.dart';
import 'parts/panel.dart';
import 'parts/tag.dart';
import 'scale.dart';
import 'state.dart';

class Summary extends StatelessWidget {
  const Summary({super.key, required this.state, this.side, this.isUnderTab = false});
  final Project state;

  /// Stands at the right of the grade.
  final Widget? side;
  final bool isUnderTab;

  @override
  Widget build(BuildContext context) {
    final look = Look.of(context), overall = state.overall, steps = state.steps, trouble = state.trouble;
    final small = look.words(size: Fonts.point);
    return Semantics(
      container: true, explicitChildNodes: true, label: 'The whole project',
      child: Panel(
        isUnderTab: isUnderTab,
        child: Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
          Row(crossAxisAlignment: CrossAxisAlignment.start, spacing: Gaps.l, children: [
            // The tab shows its name.
            Expanded(child: Semantics(header: true, label: titleOf(state), child: overall == null || steps == null ? const SizedBox() : _Words(overall, notesOnTop(state)))),
            ?side,
          ]),
          if (trouble != null) Text(trouble, style: look.words(colour: look.colours.extreme)),
          for (final warning in state.warnings)
            Text.rich(TextSpan(style: small, children: [
              TextSpan(text: '! ', style: TextStyle(color: look.colours.note)),
              if (placeOf(warning) case final place?) TextSpan(text: '$place ', style: look.words(size: Fonts.point, isCode: true)),
              namedSpan(warning.message.replaceFirst('warning: ', '')),
            ])),
          if (overall != null && steps != null) Padding(padding: const EdgeInsets.only(top: Gaps.s), child: Scale(steps: steps, heaviest: overall.heaviest?.step)),
        ]),
      ),
    );
  }
}

class _Words extends StatelessWidget {
  const _Words(this.overall, this.said);
  final Overall overall;
  final List<Said> said;

  static const _least = 'At least ';

  @override
  Widget build(BuildContext context) {
    final look = Look.of(context), colours = look.colours;
    final Overall(:heaviest, :fastest, :words, :growth) = overall;
    // Something is unknown that no run would tell.
    final isOdd = said.any((one) => one.kind == 'unknown' || one.kind == 'open'), isLeast = words.startsWith(_least);
    final name = look.words(size: Fonts.calm, isCode: true), strong = TextStyle(color: colours.text, fontWeight: Fonts.medium);
    TextSpan text(String text, [TextStyle? style]) => TextSpan(text: text, style: style);
    return Text.rich(TextSpan(style: look.words(size: Fonts.calm, colour: colours.soft), children: [
      if (isLeast) text(_least, strong.copyWith(color: isOdd ? colours.note : colours.soft)),
      text(isLeast ? words.substring(_least.length) : words, strong.copyWith(color: look.tone(overall.grade ?? 'note'))),
      text(' '),
      WidgetSpan(alignment: PlaceholderAlignment.middle, child: Tag(growth ?? 'growth unknown')),
      text(' '),
      if (heaviest != null) ...[text('Heaviest: '), text(heaviest.step, name), text(', ${_workOf(heaviest)}. ')],
      if (fastest != null && fastest.step != heaviest?.step) ...[text('Grows fastest: '), text(fastest.step, name), text('. ')],
      if (fastest?.more case final more?) text('${large(more)} '),
      if (said.isEmpty) text('Every step has a grade.'),
      for (final (:kind, text: words) in said) ...[
        if (kind == 'unknown') text('Unknown: ', TextStyle(color: colours.note)),
        TextSpan(style: TextStyle(color: kind == 'wrong' ? colours.extreme : kind == 'aged' ? colours.text : null), children: [namedSpan(words, colour: kind == 'wrong' ? null : colours.text)]),
        text(' '),
      ],
    ]));
  }
}

String _workOf(Heaviest heaviest) => switch (heaviest.mostly) {
  'learned' => '${heaviest.work} of work, learned from its last run',
  null => '${heaviest.work} of work',
  final mostly => '${heaviest.work} of work, mostly $mostly',
};

/// The line of weights. What it says is in the words above and on the cards too.
class Scale extends StatelessWidget {
  const Scale({super.key, required this.steps, required this.heaviest});
  final List<Step> steps;
  final String? heaviest;

  static const _mark = Shapes.mark + 2 * Shapes.lineMark;

  @override
  Widget build(BuildContext context) {
    final look = Look.of(context), marks = marksOf(steps, heaviest), top = marks.where((mark) => mark.isHeaviest).firstOrNull;
    final small = look.words(size: Fonts.small, line: Fonts.lineSmall);
    int share(double width) => (width * 1200).round();
    return ExcludeSemantics(
      child: LayoutBuilder(builder: (context, room) {
        final wide = room.maxWidth;
        return Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
          Row(children: [
            for (final (:grade, :width) in bands)
              Expanded(flex: share(width), child: Text(large(grade), maxLines: 1, overflow: TextOverflow.clip, softWrap: false, style: small.copyWith(color: look.tone(grade)))),
          ]),
          const SizedBox(height: Gaps.xs),
          SizedBox(
            height: Shapes.lineScale,
            child: Stack(clipBehavior: Clip.none, children: [
              Row(spacing: Shapes.lineChosen, crossAxisAlignment: CrossAxisAlignment.stretch, children: [
                // Dim, so that the marks are what one sees first.
                for (final (:grade, :width) in bands) Expanded(flex: share(width), child: ColoredBox(color: look.tone(grade).withValues(alpha: 0.5))),
              ]),
              for (final (:name, :work, :grade, :at, :isGuess, isHeaviest: _) in marks)
                Positioned(
                  left: at * wide - _mark / 2, top: Shapes.lineScale / 2 - _mark / 2, width: _mark, height: _mark,
                  child: Hint(words: '$name: $work', child: CustomPaint(painter: _Mark(look.tone(grade), look.colours.panel, isGuess: isGuess))),
                ),
            ]),
          ),
          if (top != null) ...[
            const SizedBox(height: Gaps.s),
            // As high as its text, which has a place of its own on the line.
            CustomSingleChildLayout(
              delegate: _Below(top.at),
              child: Text(
                top.at > 0.5 ? '${top.name} $heaviestSign' : '$heaviestSign ${top.name}', maxLines: 1, softWrap: false, overflow: TextOverflow.ellipsis,
                style: small.copyWith(color: look.tone(top.grade), fontWeight: Fonts.medium),
              ),
            ),
          ],
        ]);
      }),
    );
  }
}

class _Mark extends CustomPainter {
  const _Mark(this.colour, this.under, {required this.isGuess});
  final Color colour, under;
  final bool isGuess;

  @override
  void paint(Canvas canvas, Size size) {
    final middle = size.center(Offset.zero);
    canvas
      ..drawCircle(middle, size.width / 2, Paint()..color = under)
      ..drawCircle(middle, Shapes.mark / 2, Paint()..color = colour);
    if (isGuess) canvas.drawCircle(middle, Shapes.mark / 2 - Shapes.lineMark, Paint()..color = under);
  }

  @override
  bool shouldRepaint(_Mark old) => old.colour != colour || old.under != under || old.isGuess != isGuess;
}

/// Puts the name of the heaviest below its mark, on the side that has more room. Its sign stands
/// under the middle of the mark.
class _Below extends SingleChildLayoutDelegate {
  const _Below(this.at);
  final double at;

  static const _sign = 0.45 * Fonts.small;

  @override
  Size getSize(BoxConstraints room) => Size(room.maxWidth, Fonts.lineSmall);
  @override
  BoxConstraints getConstraintsForChild(BoxConstraints room) => BoxConstraints(maxWidth: room.maxWidth * max(at, 1 - at) + _sign);
  @override
  Offset getPositionForChild(Size size, Size child) => Offset(at > 0.5 ? size.width * at - child.width + _sign : size.width * at - _sign, 0);
  @override
  bool shouldRelayout(_Below old) => old.at != at;
}
