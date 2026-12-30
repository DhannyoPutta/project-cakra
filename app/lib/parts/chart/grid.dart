// A chart of coloured cells: words on both sides instead of a scale.

import 'dart:math' as math;

import 'figure.dart';
import 'format.dart';
import 'numbers.dart';
import 'paper.dart';
import 'paths.dart';
import 'plot.dart';
import 'words.dart';

/// Between two cells, and from one line of words to the next.
const _room = 2.0, _line = 15.0;

/// From one row to the next. Few rows get more room, so that their numbers are easy to read.
double _rowOf(int rows) => rows <= 5 ? 42 : rows <= 9 ? 32 : 20;

/// The same where only the colour says how much.
double _plainRowOf(int rows) => rows <= 4 ? 30 : 20;

/// Fewer colours than there are amounts, and more than anybody can tell apart.
const _steps = 60;

Drawing gridOf(Chart chart, Mark mark, Paper paper, double width) {
  final across = chart.across, up = chart.up, series = chart.series, finish = chart.finish, cells = mark.items('cells'), ramp = mark.ramp;
  if (!across.isWords || !up.isWords || cells.isEmpty) return nothing;
  final written = finish.format == null ? numberWords : numberFormat(finish.format!);
  // With a middle, all of them are of one kind, and easy to compare with the same digits.
  final hasMiddle = ramp?.middle != null, exact = numberFormat('0.00');
  final Written shortly = finish.format == null && hasMiddle ? (value) => value.abs() == 1 ? plain(value) : exact(value) : written;
  String inCell(Object value) => switch (value) {
    {'percent': final num percent} => shortPercentWords(percent.toDouble()),
    _ => valueWords(value, shortly),
  };

  /// What a cell says in it. Where only the colour says how much, somebody can want the amount too.
  List<String> saysOf(Item cell) => ramp != null ? [for (final one in cell.said.take(1)) inCell(one.value)] : [for (final one in cell.json['words'] as List) inCell(one as Object)];
  Filled paintOf(Item cell, double strength) {
    final tone = cell.json['tone'] as String, amount = cell.maybe('amount');
    if (ramp != null && (hasMiddle || amount != null)) return paper.amountOn(ramp, finish.amounts, amount ?? ramp.from + strength * (ramp.to - ramp.from));
    if (ramp != null) return paper.amountOf(tone, strength);
    // The colours of `Right` and `Wrong` are those of the series, if somebody chose others.
    final isMain = tone == 'main', index = isMain ? 0 : 1, own = index < series.length ? series[index].colour : null;
    return paper.amountOf(tone, isMain ? 0.15 + 0.5 * strength : 0.1 + 2.2 * strength, own == (isMain ? 'blue' : 'orange') ? null : own);
  }

  final columns = across.words, rows = up.words, isPlain = ramp != null && !finish.hasValues && !hasMiddle;
  final left = math.min(width * 0.35, math.max(32.0, paper.widestOf(rows) + 12));
  final wide = (width - left) / columns.length, high = isPlain ? _plainRowOf(rows.length) : ramp != null ? math.min(_rowOf(rows.length), 28) : _rowOf(rows.length);
  final name = across.name ?? '', top = ramp != null ? 2.0 : name != '' ? 41.0 : 20.0, bottom = top + rows.length * high - _room;
  Box boxOf(Item cell) => boxAt(left + cell.at_ * wide, top + cell.up * high, wide - math.min(_room, wide / 4), high - _room);
  return Plot(
    width: width, height: bottom + (ramp != null ? 20 : 4), top: top, bottom: bottom,
    labels: [
      if (ramp != null) ..._below(columns, left, wide, bottom + 16, paper) else ...[
        if (name != '') Label(left, 12, name, 'start'),
        for (final (i, words) in columns.indexed) Label(left + (i + 0.5) * wide - _room / 2, top - 9, paper.cutTo(words, wide - 4), 'middle', isClear: true),
      ],
      for (final (i, words) in rows.indexed) Label(0, top + (i + 0.5) * high - _room / 2 + 4.5, paper.cutTo(words, left - 8), 'start', isClear: ramp == null || hasMiddle),
    ],
    shapes: isPlain
        // All cells of one colour are one shape, because there can be thousands of them.
        ? [
            for (final MapEntry(key: colour, value: own) in grouped(cells, (cell) => paintOf(cell, rounded(cell.strength * _steps) / _steps).fill).entries)
              Drawn('bars', [for (final cell in own) block(boxOf(cell))].join(), colour: colour),
          ]
        : [for (final cell in cells) _cellShape(boxOf(cell), paintOf(cell, cell.strength), saysOf(cell), paper)],
    hits: () => [
      for (final cell in cells)
        () {
          final box = boxOf(cell);
          return Hit(area: box, at: topOf(box), choose: () => ChosenBox(box), tell: () => (head: cell.name, rows: factsOf(cell.said, written)));
        }(),
    ],
  );
}

extension on Item {
  /// The column of a cell, which has another name than the places of the other marks.
  double get at_ => number('across');
}

CellShape _cellShape(Box box, Filled paint, List<String> said, Paper paper) {
  // The first ones matter most. What does not fit is in the box beside the pointer.
  final lines = said.take(math.max(0, ((box.high - 2) / _line).floor())).toList();
  final words = [for (final words in lines) if (paper.wideOf(words) < box.wide - 4) words];
  return CellShape(box, paint, words.length == lines.length ? words : words.take(1).toList());
}

/// Every one, or every second one, and so on, so that they do not touch each other.
List<Label> _below(List<String> words, double left, double wide, double y, Paper paper) {
  final every = (math.min(paper.widestOf(words) + 8, 90) / wide).ceil(), right = left + words.length * wide, labels = <Label>[];
  var end = double.negativeInfinity;
  for (var i = 0; i < words.length; i += every) {
    // The last one can be wider than its cells. It then goes to the left, as far as there is room.
    final room = math.min(every * wide, right - end) - 4, own = paper.cutTo(words[i], room), half = paper.wideOf(own) / 2;
    if (2 * half > room) continue;
    final x = math.min(right - half, left + (i + 0.5) * wide - 1);
    end = x + half;
    labels.add(Label(x, y, own, 'middle'));
  }
  return labels;
}
