// Rows as lines over upright scales, each scale for one column. A thick line is the median of a group.

import 'dart:math' as math;

import 'figure.dart';
import 'format.dart';
import 'numbers.dart';
import 'paper.dart';
import 'paths.dart';
import 'plot.dart';
import 'words.dart';

/// Unless somebody wants another height.
const _height = 204.0;

/// Above the scales are the name of each and its largest number, and below its smallest one.
const _name = 14.0, _top = 44.0, _below = 22.0;

/// Between the first or the last scale and the edge.
const _side = 2.0, _apart = 8.0, _thick = 2.8;

/// Around a median, in the colour of the card, so that it stands out from the lines behind it.
const _rim = 6.0, _near = 10.0;

/// Every second group has dashes, so that the colour is not the only sign.
bool isThreadDashed(int index, bool isOwn) => isOwn || index.isOdd;

Drawing threadsOf(Chart chart, Paper paper, double width, double usual) {
  final across = chart.across, series = chart.series, finish = chart.finish;
  final marks = [
    for (final mark in chart.marks)
      if (mark.is_ == 'threads')
        (
          index: mark.series, ends: [for (final (low, high) in pointsIn(mark.json['ends'])) (low, high!)], middles: gapsIn(mark.json['middles']), rows: mark.number('rows'),
          numbers: numbersIn(mark.json['numbers']), lines: [for (final line in mark.json['lines'] as List) gapsIn(line)],
        ),
  ];
  final names = across.isWords ? across.words : const <String>[], many = names.length;
  if (names.isEmpty || marks.isEmpty) return nothing;
  final height = finish.height == null ? _height : usual, bottom = math.max(_top + 20, height - _below);
  final written = finish.format == null ? numberWords : numberFormat(finish.format!), ends = marks.first.ends;
  final step = many > 1 ? (width - 2 * _side) / (many - 1) : 0.0;
  double xOf(double at) => many > 1 ? _side + at * step : width / 2;
  final scales = [for (final (low, high) in ends) scaleOf(low, high, bottom, _top)];

  String pathOf(List<double?> values) => linePath([for (final (i, value) in values.indexed) (i.toDouble(), value == null ? null : scales[i](value))], xOf, (y) => y);
  String colourOf(int index) => inkOf(series[index].colour);
  bool isDashed(int index) => isThreadDashed(index, series[index].isDashed);
  final there = [for (final mark in marks) if (mark.middles.any((value) => value != null)) mark];

  final last = many - 1;

  /// At the edges they stand inside.
  Label label(int i, double y, String words, bool isClear) {
    final isEdge = many > 1 && (i == 0 || i == last);
    // Next to a narrow one there is more room, but nobody can know that beforehand.
    final own = paper.cutTo(words, (many > 1 ? step : width) * (isEdge && last > 1 ? 0.75 : 1) - _apart);
    final (x, anchor) = !isEdge ? (xOf(i.toDouble()), 'middle') : i == 0 ? (0.0, 'start') : (width, 'end');
    return Label(x, y, own, anchor, isClear: isClear);
  }

  Hit hitOf(int index, List<double?> values, String head, [String Function(int i)? more]) {
    final spots = [for (final (i, value) in values.indexed) if (value != null) (x: xOf(i.toDouble()), y: scales[i](value))];
    return Hit(
      far: farOf(spots), at: spots.isEmpty ? (x: -1e6, y: -1e6) : spots[(spots.length - 1) ~/ 2], choose: () => ChosenPath(pathOf(values)),
      tell: () => (
        head: head,
        rows: [
          for (final (i, name) in names.indexed)
            fact(name, values[i] == null ? 'empty' : '${written(values[i]!)}${more?.call(i) ?? ''}', i == 0 && series.length > 1 ? colourOf(index) : null),
        ],
      ),
    );
  }

  String nameOf(int index) => series.length > 1 ? '${series[index].name}, ' : '';
  return Plot(
    width: width, height: height, top: _top, bottom: bottom, reach: _near,
    shapes: [
      for (final mark in marks) Drawn(isDashed(mark.index) ? 'looseThreads' : 'threads', mark.lines.map(pathOf).join(), colour: colourOf(mark.index)),
      Drawn('scales', [for (var i = 0; i < many; i++) 'M${plain(short(xOf(i.toDouble())))},${plain(_top)}V${plain(bottom)}'].join()),
      for (final mark in there) ...[
        Drawn('line', pathOf(mark.middles), colour: 'card', thick: _rim),
        Drawn(isDashed(mark.index) ? 'longDashes' : 'line', pathOf(mark.middles), colour: colourOf(mark.index), thick: finish.thick ?? _thick),
      ],
    ],
    labels: [
      for (final (i, name) in names.indexed) ...[
        label(i, _name, name, true),
        if (ends[i].$1 != ends[i].$2) label(i, _top - 10, written(ends[i].$2), false),
        label(i, bottom + 18, written(ends[i].$1), false),
      ],
    ],
    // The medians first, because they say most.
    hits: () => [
      for (final mark in there)
        () {
          final counts = [for (final rows in mark.numbers) if (rows > 0) rows], first = counts.firstOrNull ?? 0, name = '${nameOf(mark.index)}median';
          // A column with something empty has a median of fewer rows, so then each says its own count.
          return counts.every((rows) => rows == first)
              ? hitOf(mark.index, mark.middles, '$name of ${countWords(first, 'row')}')
              : hitOf(mark.index, mark.middles, name, (i) => ' (${countWords(mark.numbers[i], 'row')})');
        }(),
      for (final mark in marks) for (final values in mark.lines) hitOf(mark.index, values, '${nameOf(mark.index)}one row'),
    ],
    newest: () => [Said.of('', countWords(marks.fold(0.0, (sum, mark) => sum + mark.rows), 'row'))],
  );
}

/// How far a place is from a line over these spots.
double Function(double x, double y) farOf(List<Spot> spots) => (x, y) {
  var best = double.infinity;
  for (var i = 0; i < spots.length; i++) {
    final from = spots[i], to = i + 1 < spots.length ? spots[i + 1] : from, wide = to.x - from.x, high = to.y - from.y, long = wide * wide + high * high;
    final share = long == 0 ? 0.0 : math.max(0.0, math.min(1.0, ((x - from.x) * wide + (y - from.y) * high) / long));
    final right = from.x + share * wide - x, down = from.y + share * high - y;
    best = math.min(best, right * right + down * down);
  }
  return math.sqrt(best);
};
