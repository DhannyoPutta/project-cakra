// How heavy the project is, step by step: what opens below its grade at the top.

import 'package:flutter/widgets.dart';

import 'look/theme.dart';
import 'look/wear.dart';
import 'named.dart';
import 'parts/hint.dart';
import 'scale.dart';
import 'state.dart';

class Weights extends StatelessWidget {
  const Weights({super.key, required this.state});
  final Project state;

  @override
  Widget build(BuildContext context) {
    final overall = state.overall, heaviest = overall?.heaviest, fastest = overall?.fastest, steps = state.steps ?? const <Step>[];
    final soft = Look.of(context).words(size: Fonts.small, line: Fonts.lineSmall, colour: Look.of(context).colours.soft);
    final known = [for (final step in steps) if (step.weight != null) step]..sort((a, b) => b.weight!.bytes.compareTo(a.weight!.bytes));
    // Whole, because nothing else says it all.
    Widget why(String words) => Padding(padding: const EdgeInsets.only(left: Shapes.mark + Gaps.s, bottom: Gaps.xs), child: Text(words, style: soft));
    return Padding(
      padding: const EdgeInsets.fromLTRB(Gaps.s, Gaps.xs, Gaps.s, Gaps.s),
      child: Column(crossAxisAlignment: CrossAxisAlignment.stretch, mainAxisSize: MainAxisSize.min, children: [
        if (known.isNotEmpty) ...[Scale(steps: steps, heaviest: heaviest?.step), const SizedBox(height: Gaps.m)],
        for (final step in known) ...[
          _Line(
            step, more: step.name != heaviest?.step ? '' : switch (heaviest!.mostly) {
              null => 'heaviest', 'learned' => 'heaviest, learned from its last run', final mostly => 'heaviest, mostly $mostly',
            },
          ),
          // Why it can be heavier than that.
          if (step.unknown case final unknown?) why(unknown.why),
        ],
        for (final step in steps) if (step.weight == null && step.unknown != null) ...[
          _Line(step),
          why(step.unknown!.why),
        ],
        if (fastest case Fastest(:final step, :final growth, :final more) when growth != null || more != null) Padding(
          padding: const EdgeInsets.only(top: Gaps.s),
          child: Text.rich(TextSpan(style: soft, children: [
            namedSpan('`$step` grows fastest${growth == null ? '' : ', as `$growth`'}.${more == null ? '' : ' ${large(more)}'}'),
          ])),
        ),
        // The row at the top has no room for them in a narrow window.
        for (final (:kind, :text) in notesOnTop(state)) if (kind == 'aged' || kind == 'later')
          Padding(padding: const EdgeInsets.only(top: Gaps.s), child: Text.rich(TextSpan(style: soft, children: [namedSpan(text)]))),
      ]),
    );
  }
}

/// One step: its name, what is special about it, and its work.
class _Line extends StatelessWidget {
  const _Line(this.step, {this.more = ''});
  final Step step;
  final String more;

  @override
  Widget build(BuildContext context) {
    final look = Look.of(context), weight = step.weight, tone = look.tone(weight?.grade ?? 'note');
    return MergeSemantics(child: SizedBox(height: Heights.item, child: Row(spacing: Gaps.s, children: [
      CustomPaint(size: const Size.square(Shapes.mark), painter: MarkPainter(tone, look.colours.card, isGuess: weight == null || weight.by == 'guess')),
      Text(step.name, maxLines: 1, softWrap: false, style: look.words(size: Fonts.calm, isCode: true)),
      Expanded(child: Text(
        more, maxLines: 1, softWrap: false, overflow: TextOverflow.ellipsis, textAlign: TextAlign.right,
        style: look.words(size: Fonts.small, line: Fonts.lineSmall, colour: look.colours.soft),
      )),
      Text(weight?.work ?? 'Unknown', style: look.words(size: Fonts.calm, colour: weight == null ? look.colours.note : null)),
    ])));
  }
}

/// The line of weights. What it says is in the list below it and on the cards too.
class Scale extends StatelessWidget {
  const Scale({super.key, required this.steps, required this.heaviest});
  final List<Step> steps;
  final String? heaviest;

  static const _mark = Shapes.mark + 2 * Shapes.lineMark;

  @override
  Widget build(BuildContext context) {
    final look = Look.of(context), small = look.words(size: Fonts.small, line: Fonts.lineSmall);
    int share(double width) => (width * 1200).round();
    return ExcludeSemantics(child: Column(crossAxisAlignment: CrossAxisAlignment.stretch, mainAxisSize: MainAxisSize.min, spacing: Gaps.xs, children: [
      Row(children: [
        for (final (:grade, :width) in bands)
          Expanded(flex: share(width), child: Text(large(grade), maxLines: 1, overflow: TextOverflow.clip, softWrap: false, style: small.copyWith(color: look.tone(grade)))),
      ]),
      SizedBox(height: Shapes.lineScale, child: LayoutBuilder(builder: (context, room) => Stack(clipBehavior: Clip.none, children: [
        Row(spacing: Shapes.lineChosen, crossAxisAlignment: CrossAxisAlignment.stretch, children: [
          // Dim, so that the marks are what one sees first.
          for (final (:grade, :width) in bands) Expanded(flex: share(width), child: ColoredBox(color: look.tone(grade).withValues(alpha: 0.5))),
        ]),
        for (final (:name, :work, :grade, :at, :isGuess, isHeaviest: _) in marksOf(steps, heaviest))
          Positioned(
            left: at * room.maxWidth - _mark / 2, top: Shapes.lineScale / 2 - _mark / 2, width: _mark, height: _mark,
            child: Hint(words: '$name: $work', child: CustomPaint(painter: MarkPainter(look.tone(grade), look.colours.card, isGuess: isGuess, rim: Shapes.lineMark))),
          ),
      ]))),
    ]));
  }
}

/// The mark of a step. It is hollow while its weight is only guessed.
class MarkPainter extends CustomPainter {
  const MarkPainter(this.colour, this.under, {required this.isGuess, this.rim = 0});
  final Color colour, under;
  final bool isGuess;

  /// So wide is the ground around it, where it lies on a line.
  final double rim;

  @override
  void paint(Canvas canvas, Size size) {
    final middle = size.center(Offset.zero);
    if (rim > 0) canvas.drawCircle(middle, Shapes.mark / 2 + rim, Paint()..color = under);
    canvas.drawCircle(middle, Shapes.mark / 2, Paint()..color = colour);
    if (isGuess) canvas.drawCircle(middle, Shapes.mark / 2 - Shapes.lineMark, Paint()..color = under);
  }

  @override
  bool shouldRepaint(MarkPainter old) => old.colour != colour || old.under != under || old.isGuess != isGuess || old.rim != rim;
}
