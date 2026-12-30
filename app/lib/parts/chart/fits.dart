// How well rows fit their groups: a block of thin lying bars for each group, the best one on top, and
// the average of all as a line through them.

import 'dart:math' as math;

import 'figure.dart';
import 'format.dart';
import 'numbers.dart';
import 'paper.dart';
import 'paths.dart';
import 'plot.dart';
import 'words.dart';

/// For what the line in the chart is called.
const _top = 20.0;

/// Of all groups together. A small one still has room for its name and how many rows it has.
const _high = 184.0, _least = 34.0, _room = 7.0, _below = 24.0;
const _last = '1 fits well';
const _ticks = [-1.0, -0.5, 0.0, 0.5, 1.0];

Drawing fitsOf(Chart chart, Paper paper, double width) {
  final series = chart.series, finish = chart.finish;
  final groups = [
    for (final mark in chart.marks)
      if (mark.is_ == 'fit' && (mark.json['values'] as List).isNotEmpty) (mark: mark, rows: mark.number('rows'), values: numbersIn(mark.json['values']), said: saidIn(mark.json['said'])),
  ];
  if (groups.isEmpty) return nothing;
  final rule = chart.marks.where((mark) => mark.is_ == 'rule').firstOrNull;
  final Written written = finish.format == null ? (value) => write(value, least: 2, digits: 2) : numberFormat(finish.format!);
  final rows = groups.fold(0.0, (sum, one) => sum + one.rows);
  final names = [for (final one in groups) (series[one.mark.series].name, countWords(one.rows, 'row'))];
  final left = math.min(width * 0.36, paper.widestOf([for (final (name, count) in names) ...[name, count]]) + 14);
  final averages = [for (final one in groups) written(one.mark.number('average'))], right = width - paper.widestOf(averages) - 10;
  final low = math.min(0.0, least([for (final one in groups) ...one.values])), xOf = scaleOf(low, 1, left, right);
  var top = _top;
  final blocks = [
    for (final one in groups)
      () {
        final high = math.max(_least, one.rows / rows * _high), start = top;
        top += high + _room;
        return (group: one, top: start, high: high, each: high / one.values.length, colour: inkOf(series[one.mark.series].colour));
      }(),
  ];
  final bottom = top - _room + 4, zero = plain(short(xOf(0)));
  final ticks = [for (final tick in _ticks) if (tick >= low - 1e-9) tick];
  String upright(double at) => 'M${plain(short(xOf(at)))},${plain(_top - 4)}V${plain(short(bottom))}';
  return Plot(
    width: width, height: bottom + _below, bottom: bottom, opacity: finish.opacity,
    shapes: [
      Drawn('line', [for (final tick in ticks) if (tick != 0) upright(tick)].join(), colour: 'gridStrong', thick: 1),
      // One step for each bar, so that many of them are one shape.
      for (final (:group, :top, high: _, :each, :colour) in blocks)
        Drawn('bars', 'M$zero,${plain(short(top))}${[for (final (i, value) in group.values.indexed) 'H${plain(short(xOf(value)))}V${(top + (i + 1) * each).toStringAsFixed(2)}'].join()}H${zero}Z', colour: colour),
      Drawn('line', upright(0), colour: inkOf('grey'), thick: 1.3),
      if (rule != null) Drawn('rule', upright(rule.at)),
    ],
    labels: [
      for (final (i, (group: _, :top, :high, each: _, colour: _)) in blocks.indexed) ...[
        Label(0, top + high / 2 - 3, paper.cutTo(names[i].$1, left - 10), 'start', isClear: true),
        Label(0, top + high / 2 + 14, paper.cutTo(names[i].$2, left - 10), 'start'),
        Label(width, top + high / 2 + 4.5, averages[i], 'end', isClear: true),
      ],
      if (rule != null) Label(xOf(rule.at), _top - 9, '${rule.name} ${written(rule.at)}', 'middle'),
      for (final tick in ticks)
        if (tick == 1) Label(xOf(tick), bottom + 17, _last, 'end')
        else if (xOf(tick) + paper.wideOf(numberWords(tick)) / 2 + 10 < right - paper.wideOf(_last)) Label(xOf(tick), bottom + 17, numberWords(tick), 'middle'),
    ],
    hits: () => [
      for (final (:group, :top, high: _, :each, :colour) in blocks)
        for (final (i, value) in group.values.indexed)
          () {
            final y = top + i * each, from = xOf(0), to = xOf(value);
            return Hit(
              area: boxAt(0, y, width, each), at: (x: math.max(from, to), y: y),
              choose: () => ChosenBox(boxAt(math.min(from, to), y, math.max(2, (to - from).abs()), math.max(2, each))),
              tell: () => (head: series[group.mark.series].name, rows: [fact('This row', numberWords(value), colour), ...factsOf(group.said)]),
            );
          }(),
    ],
  );
}
