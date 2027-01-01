// Around the wall: its groups on the left, and all files as one strip below.

import 'dart:math';

import 'package:flutter/widgets.dart' hide Column;
import 'package:flutter/widgets.dart' as widgets show Column;

import '../../core/things.dart' show Telling;
import '../../look/theme.dart';
import '../../look/wear.dart';
import '../../parts/chart/words.dart' show numberWords, percentWords;
import '../../parts/choice.dart' show Tick;
import '../../parts/list.dart';
import '../../parts/scrolled.dart';
import '../../state.dart' show inGroups, large, sentence;
import '../around.dart';
import 'plan.dart';
import 'told.dart';
import 'wall_lens.dart';

class WallGroups extends StatelessWidget {
  const WallGroups(this.lens, {super.key});
  final WallLens lens;

  /// More rows than that help nobody. The search finds the others.
  static const _most = 300;

  @override
  Widget build(BuildContext context) {
    final WallLens(:order, :all, :tellings, :told, :asks, :trouble, :columns) = lens;
    final pair = all.pair, most = all.groups.fold(1, (most, one) => max(most, one.members.length));
    return sideOf(about: 'What is in it', [
      if (tellings == null) const Note('Looking for tables about these files…')
      else if (tellings.length > 1 || told != null) ...[
        const SideTitle('What is known comes from'),
        PickList(
          words: 'The table about the files', isLow: true, value: told == null ? '' : _nameOf(told.from), hint: 'No table', isCode: true,
          all: [for (final one in tellings) Choice(_nameOf(one))], onPick: (name) => lens.readTold(tellings.firstWhere((one) => _nameOf(one) == name)),
        ),
        const SizedBox(height: Gaps.xs),
        if (told != null && told.many < lens.things.names.length)
          Tick('Only files in ${_nameOf(told.from)}', isOn: order.isOnlyTold, onTurn: (isOn) => lens.order = order.copy(isOnlyTold: isOn, only: () => null)),
      ],
      if (asks != null) MayRead(asks: asks, does: 'Read it', onYes: lens.sayYes),
      if (trouble != null) Note(sentence(large(trouble))),
      if (told != null && told.lost > 0) Note('${inGroups(told.lost)} of its rows name no file here.'),
      const SideTitle('Groups'),
      PickList(
        words: 'Groups by', isLow: true, value: order.group ?? '', all: [
          const Choice('', words: 'No groups'),
          for (final one in columns) if (!one.isNumber) Choice(one.name),
          if (pair != null) Choice(Order.pairs, words: '${pair.truth.name} → ${pair.guess.name}'),
        ],
        onPick: (name) => lens.order = order.copy(group: () => name.isEmpty ? null : name, only: () => null),
      ),
      const SizedBox(height: Gaps.s),
      if (order.group != null) ...[
        for (final one in all.groups.take(_most)) SideRow(
          one.name ?? 'without a group', many: inGroups(one.members.length), isOn: order.only != null && order.only == one.name,
          share: one.members.length / most, wrong: one.wrong / one.members.length,
          said: pair == null || one.wrong == 0 ? null : '${percentWords(one.wrong / one.members.length * 100)} wrong',
          onPress: () => lens.order = order.copy(only: () => order.only == one.name ? null : one.name),
        ),
        if (all.groups.length > _most) Note('${inGroups(all.groups.length - _most)} more groups. The search finds them.'),
      ],
      if (lens.things.leftOut > 0) Padding(padding: const EdgeInsets.only(top: Gaps.m), child: Note('${inGroups(lens.things.leftOut)} hidden files and links do not show.')),
    ]);
  }

  static String _nameOf(Telling one) => one.result == null || one.result == 'output' ? one.step : '${one.step}.${one.result}';
}

/// All files in their order. The orange part of each column is how many there are wrong, true to
/// scale, and one wrong file among thousands still shows as a thin line.
class WallOverview extends StatelessWidget {
  const WallOverview(this.lens, {super.key});
  final WallLens lens;

  @override
  Widget build(BuildContext context) {
    final plan = lens.plan, look = Look.of(context), sure = plan.sure, soft = look.words(size: Fonts.small, line: Fonts.lineSmall, colour: look.colours.soft);
    final wrong = plan.wrong;
    return Padding(
      padding: const EdgeInsets.fromLTRB(Gaps.m, Gaps.s, Gaps.m, Gaps.s),
      child: widgets.Column(crossAxisAlignment: CrossAxisAlignment.stretch, spacing: Gaps.xs, children: [
        ListenableBuilder(listenable: lens.span, builder: (_, _) => Row(children: [
          Expanded(child: Text(_seen, maxLines: 1, overflow: TextOverflow.ellipsis, style: soft)),
          if (plan.pair != null) Text(wrong == 0 ? 'none wrong' : '${inGroups(wrong)} wrong, in orange', style: soft),
          if (sure != null) Text('   the line: ${_nameOfSure()}, up to ${numberWords(_highest(sure))}', style: soft),
        ])),
        Expanded(child: Ribbon(
          span: lens.span, about: 'All files as one strip', said: (_) => _seen,
          paint: (canvas, size, look) => _paint(canvas, size, look, plan),
        )),
      ]),
    );
  }

  String _nameOfSure() => lens.columns.where((one) => identical(one.numbers, lens.plan.sure)).firstOrNull?.name ?? '';

  String get _seen {
    final many = lens.plan.many, from = lens.span.from.round() + 1, to = lens.span.to.round();
    return many == 0 ? 'nothing' : 'You see ${inGroups(min(from, many))} to ${inGroups(min(to, many))} of ${inGroups(many)}';
  }

  static double _highest(List<double?> all) => all.fold(0.0, (most, one) => max(most, (one ?? 0).abs()));

  static void _paint(Canvas canvas, Size size, Look look, Plan plan) {
    final many = plan.many, colours = look.colours;
    if (many == 0 || size.width < 2) return;
    // Not more columns than files, so that each file of a small folder has a width of its own.
    final columns = min(size.width ~/ 3, many), wide = size.width / columns, pair = plan.pair, sure = plan.sure, highest = sure == null ? 0.0 : _highest(sure);
    final back = Paint()..color = colours.seriesCalm, wrongIn = Paint()..color = colours.seriesOrange, edge = Paint()..color = colours.panel;
    final line = Path(), isNamed = plan.groups.length > 1 && plan.groups.length < size.width / 4;
    // The names of the groups stand above, or nobody could read them on the orange.
    final top = isNamed ? Fonts.lineSmall : 0.0, high = size.height - top;
    var isBegun = false;
    for (var i = 0; i < columns; i++) {
      final from = i * many ~/ columns, to = max(from + 1, (i + 1) * many ~/ columns), left = i * wide;
      var wrong = 0, sum = 0.0, known = 0;
      for (var place = from; place < to; place++) {
        final thing = plan.thingAt(place);
        if (pair != null && (isWrong(pair, thing) ?? false)) wrong++;
        if (sure?[thing] case final number?) {
          sum += number.abs();
          known++;
        }
      }
      canvas.drawRect(Rect.fromLTWH(left, top, wide - (wide > 4 ? 1 : 0), high), back);
      if (wrong > 0) {
        final tall = max(2.0, wrong / (to - from) * high);
        canvas.drawRect(Rect.fromLTWH(left, size.height - tall, wide - (wide > 4 ? 1 : 0), tall), wrongIn);
      }
      if (known > 0 && highest > 0) {
        final y = top + (high - 2) * (1 - sum / known / highest) + 1;
        isBegun ? line.lineTo(left + wide / 2, y) : line.moveTo(left + wide / 2, y);
        isBegun = true;
      }
    }
    if (isBegun) {
      canvas.drawPath(line, Paint()
        ..color = colours.text
        ..style = PaintingStyle.stroke
        ..strokeWidth = 1.2);
    }
    if (isNamed) {
      for (var i = 1; i < plan.groups.length; i++) {
        canvas.drawRect(Rect.fromLTWH(plan.beforeOf(i) / many * size.width - 1, 0, 2, size.height), edge);
      }
      for (final (i, group) in plan.groups.indexed) {
        final left = plan.beforeOf(i) / many * size.width + Gaps.xs, room = group.members.length / many * size.width - 2 * Gaps.xs;
        if (group.name == null || room < 24) continue;
        final name = TextPainter(
          text: TextSpan(text: group.name, style: look.words(size: Fonts.small, line: Fonts.lineSmall, colour: colours.soft)),
          textDirection: TextDirection.ltr, maxLines: 1, ellipsis: '…',
        )..layout(maxWidth: room);
        name.paint(canvas, Offset(left, 0));
        name.dispose();
      }
    }
  }
}
