// A funnel: how many are left after each step, with its share of the step before.

import 'dart:math' as math;

import 'figure.dart';
import 'format.dart';
import 'numbers.dart';
import 'paper.dart';
import 'paths.dart';
import 'plot.dart';
import 'words.dart';

/// For the shares on the right.
const _right = 38.0;

Drawing stagesOf(Chart chart, Mark mark, Paper paper, double width) {
  final up = chart.up, series = chart.series, finish = chart.finish, tints = finish.tints, lengths = mark.items('lengths');
  if (!up.isWords || lengths.isEmpty) return nothing;
  final names = up.words, written = finish.format == null ? numberWords : numberFormat(finish.format!), own = mark.series < series.length ? series[mark.series].colour : 'blue';
  // From the first letter of a name to that of the next one, and how high the bar below it is.
  final (row, thick) = lengths.length <= 6 ? (40.0, 16.0) : (32.0, 9.0);
  final top = most(lengths.map((one) => one.value)), largest = top == 0 ? 1.0 : top;
  Box boxOf(Item one) => boxAt(0, one.up * row + 20, one.value / largest * (width - _right), thick);
  // A little calmer each time.
  String colourOf(int up) => tints?[up] != null ? inkOf(tints![up]!) : paper.amountOf('main', math.max(0.3, 0.6 - 0.1 * up), own == 'blue' ? null : own).fill;
  String? shareOf(Item one) => switch (one.said.firstOrNull?.value) {
    {'count': final num count, 'all': final num all} => all == 0 ? 'none' : shortPercentWords(count / all * 100),
    _ => null,
  };
  return Plot(
    width: width, height: names.length * row,
    labels: [
      for (final one in lengths)
        if ((one.up * row, written(one.value)) case (final y, final value)) ...[
          Label(0, y + 14, paper.cutTo(wordIn(names, one.up), width - paper.wideOf(value) - apart), 'start', isClear: true),
          Label(width, y + 14, value, 'end', isClear: true),
          if (shareOf(one) case final share?) Label(width, y + 20 + thick / 2 + 4.5, share, 'end'),
        ],
    ],
    shapes: [for (final one in lengths) Drawn('bars', block(boxOf(one)), colour: colourOf(one.up))],
    hits: () => [
      for (final one in lengths)
        Hit(
          area: boxAt(0, one.up * row, width, row), at: topOf(boxOf(one)), choose: () => ChosenBox(boxOf(one)),
          tell: () => (head: wordIn(names, one.up), rows: factsOf(one.said, written)),
        ),
    ],
  );
}
