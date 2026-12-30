// The parts of a line in rows below each other. All have the same scale, so that their sizes compare.

import 'dart:math' as math;

import 'axes.dart';
import 'figure.dart';
import 'format.dart';
import 'numbers.dart';
import 'paper.dart';
import 'paths.dart';
import 'plot.dart';
import 'words.dart';

/// The name above each row.
const _name = 19.0, _gap = 9.0, _below = 24.0;

/// Above the lowest number of a row, two numbers need so much room between them.
const _apart = 16.0;
const _thickLine = 1.8, _thickBar = 2.2;

/// So much of the height is for the numbers themselves.
const _share = 0.72;

typedef _Layer = ({bool isLine, int series, List<Point> points});

Drawing belowOfEach(Chart chart, Paper paper, double width, double height) {
  final across = chart.across, up = chart.up, series = chart.series, finish = chart.finish;
  final (from: low, to: high) = across.isWords ? (from: null, to: null) : (from: across.from, to: across.to);
  bool isIn(double at) => at >= (low ?? double.negativeInfinity) && at <= (high ?? double.infinity);
  final List<_Layer> layers = [
    for (final mark in chart.marks)
      if (mark.is_ == 'line' || mark.is_ == 'bars')
        (isLine: mark.is_ == 'line', series: mark.series, points: [for (final (at, value) in mark.points) if (isIn(at) && (value == null || value.isFinite)) (at, value)]),
  ];
  final bars = [for (final layer in layers) if (!layer.isLine) layer];
  final rows = <({String name, List<_Layer> own, double low, double high})>[];
  for (final own in [for (final layer in layers) if (layer.isLine) [layer], if (bars.isNotEmpty) bars]) {
    final values = [for (final layer in own) for (final (_, value) in layer.points) ?value];
    if (values.isEmpty) continue;
    // A bar begins at nothing.
    if (!own.first.isLine) values.add(0);
    rows.add((name: series[own.first.series].name, own: own, low: least(values), high: most(values)));
  }
  if (rows.isEmpty) return nothing;
  final ats = {for (final layer in layers) for (final (at, _) in layer.points) at}.toList()..sort();
  // Halves, because all together can be more than a number can be.
  final spans = [for (final row in rows) row.high / 2 - row.low / 2];
  final all = spans.fold(0.0, (sum, span) => sum + span / rows.length) * rows.length;

  final format = finish.format ?? up.format, written = format == null ? numberWords : numberFormat(format);
  var top = 0.0;
  final placed = [
    for (final (i, row) in rows.indexed)
      () {
        final high = math.max(4.0, all > 0 ? spans[i] / all * height * _share : 0), start = top, base = top + _name + high;
        top = base + _gap;
        // The first one has its own numbers, and of the others one is enough to know where they are.
        final isRound = row.low > 0 || row.high < 0 || i == 0;
        final ticks = isRound ? ticksIn(row.low, row.high, i == 0 ? (high / _apart).floor().clamp(2, 4) : 2).take(i == 0 ? 4 : 1).toList() : [0.0];
        return (row: row, top: start, yOf: scaleOf(row.low, row.high, base, base - high), ticks: ticks, words: format == null ? tickWords(ticks) : [for (final tick in ticks) written(tick)]);
      }(),
  ];
  final bottom = top - _gap, right = width - paper.widestOf([for (final one in placed) ...one.words]) - 10;
  final (:xOf, :slot, :from, :to) = acrossOf(across, ats, right);
  final placeOf = wordsAt(across, ats);
  final near = ats.length > 1 ? (xOf(ats.last) - xOf(ats.first)) / (ats.length - 1) : right;
  final bar = math.max(0.6, math.min(finish.thick ?? _thickBar, near * 0.8));
  String colourOf(int index) => inkOf(series[index].colour);

  final shapes = [
    for (final (:row, top: _, :yOf, :ticks, words: _) in placed) ...[
      if (finish.hasGrid && ticks.isNotEmpty)
        Drawn('line', [for (final tick in ticks) 'M0,${plain(short(yOf(tick)))}H${plain(short(right))}'].join(), colour: 'gridStrong', thick: 1),
      for (final (:isLine, series: index, :points) in row.own)
        isLine
            ? Drawn('line', linePath(points, xOf, yOf), colour: colourOf(index), thick: finish.thick ?? _thickLine)
            : Drawn('line', [for (final (at, value) in points) 'M${spot(xOf(at), yOf(0))}V${plain(short(yOf(value ?? 0)))}'].join(), colour: colourOf(index), thick: bar),
    ],
  ];
  final labels = <Label>[];
  for (final (:row, :top, :yOf, :ticks, :words) in placed) {
    labels.add(Label(0, top + 11, row.name, 'start', isClear: true));
    for (final (i, tick) in ticks.indexed) {
      labels.add(Label(width, yOf(tick) + 4.5, words[i], 'end'));
    }
    for (final (isLine: _, series: _, :points) in row.own.skip(1)) {
      // What stands out most is said, because it is what one looks for.
      final (at, value) = inOrder(points, (one, other) => (other.$2 ?? 0).abs().compareTo((one.$2 ?? 0).abs())).firstOrNull ?? (0.0, null);
      if (value == null) continue;
      final said = '${placeOf(at, false)}, ${written(value.abs() >= 10 ? nearest(value) : value)}', isLeft = xOf(at) - 8 > paper.wideOf(said);
      labels.add(Label(xOf(at) + (isLeft ? -7 : 7), yOf(value) + (value < 0 ? 3 : 9), said, isLeft ? 'end' : 'start', isClear: true, isOver: true));
    }
  }
  // Of two at the same place, the last one counts.
  final known = [for (final layer in layers) (index: layer.series, values: {for (final (at, value) in layer.points) at: value})];
  List<({int index, double value})> valuesAt(double at) => [for (final (:index, :values) in known) if (values[at] case final value?) (index: index, value: value)];
  Scale rowOf(int index) => placed.firstWhere((one) => one.row.own.any((layer) => layer.series == index)).yOf;
  return Plot(
    width: width, height: bottom + _below, right: right, bottom: bottom, shapes: shapes, reach: Reach.line, opacity: finish.opacity,
    labels: [...labels, ...belowOf(across, ats, paper, from: from, to: to, slot: slot, right: right, y: bottom + _below - 7, middleOf: xOf, placeOf: placeOf)],
    hits: () => [
      for (final (i, at) in ats.indexed)
        () {
          final x = xOf(at), start = i == 0 ? 0.0 : (xOf(ats[i - 1]) + x) / 2, end = i == ats.length - 1 ? width : (xOf(ats[i + 1]) + x) / 2;
          final own = valuesAt(at), spots = [for (final (:index, :value) in own) (x: x, y: rowOf(index)(value), colour: colourOf(index))];
          return Hit(
            area: boxAt(start, 0, end - start, bottom + _below), at: (x: x, y: spots.firstOrNull?.y ?? 0), choose: () => ChosenPlace(spots),
            tell: () => (
              head: across.isNumber && (across.name ?? '') != '' ? '${across.name} ${placeOf(at, true)}' : placeOf(at, true),
              rows: [for (final (:index, :value) in own) fact(series[index].name, written(value), colourOf(index))],
            ),
          );
        }(),
    ],
    newest: () => [Said.of('', placeOf(ats.last, false)), for (final (:index, :value) in valuesAt(ats.last).take(1)) Said.of(series[index].name, value)],
  );
}
