// Around the lines: how bad they are and what repeats on the left, all of the file below, and the
// picked line on the right.

import 'dart:math';

import 'package:flutter/widgets.dart' hide Column;
import 'package:flutter/widgets.dart' as widgets show Column;

import '../../look/theme.dart';
import '../../look/wear.dart';
import '../../parts/button.dart';
import '../../parts/scrolled.dart';
import '../../state.dart' show inGroups;
import '../around.dart';
import 'lines_lens.dart';
import 'lines_view.dart' show levelColour;

const _levels = [('error', 'Errors'), ('warning', 'Warnings'), ('info', 'Info'), ('debug', 'Debug')];

class LinesGroups extends StatelessWidget {
  const LinesGroups(this.lens, {super.key});
  final LinesLens lens;

  @override
  Widget build(BuildContext context) {
    final LinesLens(:sum, :asks, :only) = lens;
    final look = Look.of(context);
    if (sum == null) {
      return sideOf(about: 'What is in it', [
        const SideTitle('All lines'),
        if (asks != null) MayRead(asks: asks, does: 'Count them', onYes: lens.sayYes) else const Note('Counting…'),
      ]);
    }
    final all = max(1, sum.lines), kinds = sum.kinds;
    return sideOf(about: 'What is in it', [
      const SideTitle('Show'),
      SideRow('All lines', many: inGroups(sum.lines), isOn: lens.isAll, onPress: () => lens.only = (level: null, kind: null)),
      if (sum.levels.hasSome) for (final (level, name) in _levels) if (sum.levels.of(level) case final many when many > 0) SideRow(
        name, many: inGroups(many), share: many / all, colour: levelColour(look, level), isOn: only.level == level,
        onPress: () => lens.only = (level: only.level == level ? null : level, kind: null),
      ),
      if (kinds.isNotEmpty) ...[
        const SideTitle('What repeats'),
        for (final one in kinds) SideRow(
          // The time in front is in all of them.
          _shown(one.text), many: inGroups(one.count), isCode: true, isOn: only.kind == one.text,
          onPress: () => lens.only = (level: null, kind: only.kind == one.text ? null : one.text),
        ),
        const Padding(padding: EdgeInsets.only(top: Gaps.s), child: Note('Lines that are the same except for their numbers.')),
      ],
    ]);
  }

  static String _shown(String kind) {
    final rest = kind.replaceFirst(RegExp(r'^[#\s\W]+'), '');
    return rest.isEmpty ? kind : rest;
  }
}

class LinesOverview extends StatelessWidget {
  const LinesOverview(this.lens, {super.key});
  final LinesLens lens;

  String get _seen {
    final rows = lens.rows.where((one) => one.at >= lens.span.from && one.at < lens.span.to), first = rows.firstOrNull?.number, last = rows.lastOrNull?.number;
    if (first != null && last != null) return 'You see line ${inGroups(first)} to ${inGroups(last)} of ${inGroups(lens.sum!.lines)}';
    return 'You see ${sizeWords(lens.span.from.round())} to ${sizeWords(lens.span.to.round())} of ${sizeWords(lens.bytes)}';
  }

  @override
  Widget build(BuildContext context) {
    final look = Look.of(context), soft = look.words(size: Fonts.small, line: Fonts.lineSmall, colour: look.colours.soft), levels = lens.sum?.levels;
    return Padding(
      padding: const EdgeInsets.fromLTRB(Gaps.m, Gaps.s, Gaps.m, Gaps.s),
      child: widgets.Column(crossAxisAlignment: CrossAxisAlignment.stretch, spacing: Gaps.xs, children: [
        ListenableBuilder(listenable: lens.span, builder: (_, _) => Row(children: [
          Expanded(child: Text(_seen, maxLines: 1, overflow: TextOverflow.ellipsis, style: soft)),
          if (levels != null && levels.hasSome) for (final (level, one, many) in const [('error', 'error', 'errors'), ('warning', 'warning', 'warnings')]) Padding(
            padding: const EdgeInsets.only(left: Gaps.m), child: Means(levelColour(look, level)!, '${inGroups(levels.of(level))} ${levels.of(level) == 1 ? one : many}'),
          ),
        ])),
        Expanded(child: Ribbon(span: lens.span, about: 'All of the text as one strip', said: (_) => _seen, paint: (canvas, size, look) => _paint(canvas, size, look, lens.places))),
      ]),
    );
  }

  /// Each column has as much red as there are errors among its lines, and one of them still shows.
  static void _paint(Canvas canvas, Size size, Look look, List<Levels> places) {
    canvas.drawRect(Offset.zero & size, Paint()..color = look.colours.seriesCalm);
    final wide = size.width / max(1, places.length);
    for (final (i, place) in places.indexed) {
      final all = place.all;
      if (all == 0) continue;
      var bottom = size.height;
      for (final level in const ['error', 'warning']) {
        final many = place.of(level);
        if (many == 0) continue;
        final high = max(3.0, many / all * size.height);
        canvas.drawRect(Rect.fromLTWH(i * wide, max(0, bottom - high), max(1.5, wide - 0.5), high), Paint()..color = levelColour(look, level)!);
        bottom -= high;
      }
    }
  }
}

class LinesPicked extends StatelessWidget {
  const LinesPicked(this.lens, {super.key});
  final LinesLens lens;

  @override
  Widget build(BuildContext context) {
    final line = lens.line, look = Look.of(context), sum = lens.sum;
    if (line == null) return sideOf(const [Note('Click a line to see all of it here.')], about: 'Picked');
    final others = sum?.kinds.where((one) => one.text == line.kind).firstOrNull?.count;
    // What shows can move away from it.
    return ListenableBuilder(listenable: lens.span, builder: (context, _) => sideOf(about: 'Picked', [
      Text(asPrinted(line.text), style: look.words(size: Fonts.point, line: Fonts.line, isCode: true)),
      if (line.isCut) const Padding(padding: EdgeInsets.only(top: Gaps.s), child: Note('This is only its start. The line is very long.')),
      const SizedBox(height: Gaps.m),
      Facts([
        if (line.number case final number?) Facts.one('line', '${inGroups(number)} of ${inGroups(sum!.lines)}') else Facts.one('begins at byte', inGroups(line.at)),
        if (line.level case final level?) Facts.one('says', level, switch (level) { 'error' => 'extreme', 'warning' => 'note', _ => null }),
        if (sum != null) Facts.one('lines like it', others == null ? 'none' : inGroups(others - 1)),
      ]),
      if (!lens.isPickedSeen) const Padding(padding: EdgeInsets.only(top: Gaps.s), child: Note('It is out of view now.')),
      const SizedBox(height: Gaps.m),
      Wrap(spacing: Gaps.s, runSpacing: Gaps.s, children: [
        if (!lens.isPickedSeen) Button('Go there', isLow: true, onPress: lens.bring),
        if (others != null && lens.only.kind == null) Button('Only lines like it', isLow: true, onPress: () => lens.only = (level: null, kind: line.kind)),
        if (!lens.isAll) Button('Show what is around it', isLow: true, onPress: () => lens.only = (level: null, kind: null)),
      ]),
    ]));
  }
}
