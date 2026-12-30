// A small line chart for each series, all with the same axes.

import 'axes.dart';
import 'figure.dart';
import 'format.dart';
import 'numbers.dart';
import 'paper.dart';
import 'paths.dart';
import 'plot.dart';
import 'words.dart';

/// From one chart to the next.
const _roomWide = 14.0, _roomHigh = 10.0;

/// So wide a chart is at least, and so wide it becomes if its name needs that.
const _narrow = (least: 90.0, most: 150.0);

/// Its name, and the chart below.
const _name = 20.0, _high = 58.0, _thick = 1.6;

/// So many of them say their newest value below the chart.
const _few = 3;

Drawing panelsOf(Chart chart, Paper paper, double width) {
  final across = chart.across, up = chart.up, series = chart.series, finish = chart.finish;
  final (endFrom, endTo) = across.isWords ? (null, null) : (across.from, across.to);
  bool isIn(double at) => at >= (endFrom ?? double.negativeInfinity) && at <= (endTo ?? double.infinity);
  final lines = [
    for (final mark in chart.marks)
      if (mark.is_ == 'line') (mark: mark, name: series[mark.series].name, points: mark.points, colour: inkOf(series[mark.series].colour)),
  ];
  final values = [for (final line in lines) for (final (at, value) in line.points) if (value != null && isIn(at)) value];
  if (values.isEmpty) return nothing;
  final (:from, :to, ticks: _, words: _) = upOf(up, values);
  final format = finish.format ?? up.format, written = format == null ? numberWords : (chart.percent == null ? numberFormat : percentFormat)(format);
  final ats = {for (final line in lines) for (final (at, _) in line.points) if (isIn(at)) at}.toList()..sort();
  final placeOf = wordsAt(across, ats);
  final newest = [for (final line in lines) line.points.reversed.where((point) => point.$2 != null && isIn(point.$1)).firstOrNull];
  final least = paper.widestOf([for (final (i, line) in lines.indexed) line.name + written(newest[i]?.$2 ?? 0)]) + apart;
  final columns = ((width + _roomWide) / (least.clamp(_narrow.least, _narrow.most) + _roomWide)).floor().clamp(1, lines.length);
  final wide = (width - (columns - 1) * _roomWide) / columns, high = _name + _high + _roomHigh;
  final acrossIn = acrossOf(across, ats, wide).xOf;
  final panels = [
    for (final (i, line) in lines.indexed)
      () {
        final x = i % columns * (wide + _roomWide), y = i ~/ columns * high;
        return (line: line, x: x, y: y, xOf: (double at) => x + acrossIn(at), yOf: placed(up.isNumber && up.isLog, from, to, y + _name + _high, y + _name), newest: newest[i]);
      }(),
  ];
  // With ends that somebody chose, some of it can be outside.
  final isCut = up.isNumber && (up.from != null || up.to != null);
  final height = (lines.length / columns).ceil() * high - _roomHigh + 4;
  return Plot(
    width: width, height: height, opacity: finish.opacity,
    says: 'each from ${written(from)} to ${written(to)}, ${ats.length > 1 ? '${placeOf(ats.first, false)} to ' : ''}${placeOf(ats.last, false)}',
    shapes: [
      if (finish.hasGrid)
        Drawn('line', [for (final panel in panels) for (final low in [_name, _name + _high]) 'M${plain(panel.x)},${plain(panel.y + low)}h${plain(wide)}'].join(), colour: 'gridStrong', thick: 1),
      for (final (:line, :x, :y, :xOf, :yOf, newest: _) in panels)
        Drawn(
          'line', linePath([for (final point in line.points) if (isIn(point.$1)) point], xOf, yOf), colour: line.colour, thick: finish.thick ?? _thick,
          window: isCut ? boxAt(x, y + _name - 1, wide, _high + 2) : null,
        ),
    ],
    labels: [
      for (final (:line, :x, :y, xOf: _, yOf: _, :newest) in panels)
        if (newest == null ? '' : written(newest.$2!) case final value) ...[
          Label(x, y + 12, paper.cutTo(line.name, wide - paper.wideOf(value) - apart), 'start', isClear: true),
          Label(x + wide, y + 12, value, 'end'),
        ],
    ],
    hits: () => [
      for (final (:line, :x, :y, :xOf, :yOf, newest: _) in panels)
        ...() {
          final rows = line.mark.json['rows'] as List?;
          final own = [for (final (i, (at, value)) in line.points.indexed) if (isIn(at) && value != null && value >= from && value <= to) (at: at, value: value, rows: rows?[i] as num?)];
          double between(int i) => (xOf(own[i].at) + xOf(own[i + 1].at)) / 2;
          return [
            for (final (i, (:at, :value, :rows)) in own.indexed)
              () {
                final left = i == 0 ? x : between(i - 1), right = i == own.length - 1 ? x + wide : between(i);
                return Hit(
                  area: boxAt(left, y, right - left, _name + _high), at: (x: xOf(at), y: yOf(value)), choose: () => ChosenDot(line.colour),
                  tell: () => (
                    head: line.name,
                    rows: [
                      fact(across.isNumber ? across.name ?? '' : '', placeOf(at, true)), fact(up.name ?? '', written(value)),
                      if (rows != null) fact('Rows', numberWords(rows.toDouble())),
                    ],
                  ),
                );
              }(),
          ];
        }(),
    ],
    newest: () {
      final there = [for (final panel in panels) if (panel.newest?.$1 == ats.last) panel];
      return [
        Said.of('', placeOf(ats.last, false)), for (final panel in there.take(_few)) Said.of(panel.line.name, panel.newest!.$2),
        if (there.length > _few) Said.of('', 'and ${there.length - _few} more'),
      ];
    },
  );
}
