// Where a table is empty: a column for each of its columns, from the first row to the last.

import 'dart:math' as math;

import 'figure.dart';
import 'numbers.dart';
import 'paper.dart';
import 'paths.dart';
import 'plot.dart';
import 'words.dart';

/// For the names above and the shares below.
const _top = 20.0, _below = 22.0, _room = 6.0;

/// How strong the colour is of a band where only one row is empty, so that nobody misses it.
const _least = 0.3;

Drawing bandsOf(Chart chart, Mark mark, Paper paper, double width, double height) {
  final bands = [for (final one in mark.items('bands')) (first: one.number('first'), rows: one.number('rows'), empty: numbersIn(one.json['empty']))];
  if (!chart.across.isWords || bands.isEmpty) return nothing;
  final columns = chart.across.words, series = chart.series;
  final there = series.isEmpty ? 'calm' : series[0].colour, empty = series.length < 2 ? 'orange' : series[1].colour;
  final wide = (width + _room) / columns.length, room = math.min(_room, wide / 5), free = wide - room;
  final bottom = height - _below, high = (bottom - _top) / bands.length;
  // Few of them stay apart. Many would be mostly gaps.
  final gap = high >= 4 ? 1.0 : 0.0;
  Box boxOf(int column, int from, int to) => boxAt(column * wide, _top + from * high, free, (to - from) * high - gap);
  String colourOf(double share) => share == 0 ? inkOf(there) : share == 1 ? inkOf(empty) : paper.paintBetween(there, empty, _least + (1 - _least) * share);

  final shapes = [
    for (var column = 0; column < columns.length; column++) ...[
      if (gap == 0) Drawn('bars', block(boxOf(column, 0, bands.length)), colour: inkOf(there)),
      for (final MapEntry(key: colour, value: own) in grouped([
        for (final (i, band) in bands.indexed) if (band.empty[column] / band.rows case final share when share > 0 || gap > 0) (i, colourOf(share)),
      ], (one) => one.$2).entries)
        Drawn('bars', [for (final (i, _) in own) block(boxOf(column, i, i + 1), 0)].join(), colour: colour),
    ],
  ];
  final all = bands.fold(0.0, (sum, band) => sum + band.rows);
  final labels = <Label>[];
  for (final (column, name) in columns.indexed) {
    final gone = bands.fold(0.0, (sum, band) => sum + band.empty[column]), share = shortPercentWords(gone / all * 100);
    labels.add(Label(column * wide, 12, paper.cutTo(name, free), 'start', isClear: true));
    // The box beside the pointer has those that do not fit.
    if (paper.wideOf(share) <= free) labels.add(Label(column * wide, bottom + 16, gone == 0 && paper.wideOf('none') <= free ? 'none' : share, 'start'));
  }
  return Plot(
    width: width, height: height, top: _top, bottom: bottom, labels: labels, shapes: shapes,
    hits: () => [
      for (final (column, name) in columns.indexed)
        for (final (i, (:first, :rows, :empty)) in bands.indexed)
          () {
            final box = boxOf(column, i, i + 1);
            return Hit(
              area: boxAt(box.x, box.y, box.wide, high), at: topOf(box), choose: () => ChosenBox(boxAt(box.x, box.y, box.wide, math.max(2, box.high))),
              tell: () {
                final where = rows == 1 ? 'row ${numberWords(first)}' : 'rows ${numberWords(first)} to ${numberWords(first + rows - 1)}';
                final value = {'count': empty[column], 'all': rows, 'of': rows == 1 ? 'this row' : 'these ${countWords(rows, 'row')}'};
                return (head: '$name, $where', rows: rowsOf(Said.of('Empty', value)));
              },
            );
          }(),
    ],
  );
}
