// A treemap: a box for each group, as large as its share.

import 'dart:math' as math;

import 'figure.dart';
import 'format.dart';
import 'numbers.dart';
import 'paper.dart';
import 'paths.dart';
import 'plot.dart';
import 'words.dart';

/// How much wider strong letters are.
const _bold = 1.2;

/// Between two boxes.
const _room = 2.0;

/// How far the lightest one is from the main colour, on the way to the lightest there is.
const _lighter = 0.4;

Drawing tilesOf(Chart chart, Mark mark, Paper paper, double width, double height) {
  final up = chart.up, series = chart.series, finish = chart.finish, tints = finish.tints, there = [for (final tile in mark.items('tiles')) if (tile.value > 0) tile];
  if (!up.isWords || there.isEmpty) return nothing;
  final names = up.words, written = finish.format == null ? numberWords : numberFormat(finish.format!), own = mark.series < series.length ? series[mark.series].colour : 'blue';
  Filled paintOf(Item tile) {
    final paint = tints?[tile.up] ?? (tile.flag('is_rest') ? 'grey' : null);
    if (paint != null) return (fill: inkOf(paint), ink: paper.inkOn(paint));
    return paper.amountOf('main', 1 - _lighter * tile.strength, own == 'blue' ? null : own);
  }

  // The rest is last, also if it is large.
  final sorted = inOrder(there, (a, b) => a.flag('is_rest') == b.flag('is_rest') ? b.value.compareTo(a.value) : a.flag('is_rest') ? 1 : -1);
  final all = [
    for (final (tile, (:x, :y, :wide, :high)) in _placed(sorted, boxAt(0, 0, width + _room, height + _room)))
      (tile: tile, box: boxAt(x, y, math.max(1, wide - _room), math.max(1, high - _room)), paint: paintOf(tile)),
  ];
  final labels = <Label>[];
  for (final (:tile, :box, paint: (fill: _, :ink)) in all) {
    final room = (box.wide - 16) / _bold, name = wordIn(names, tile.up), amount = written(tile.value);
    // Fewer letters say nothing. The box beside the pointer has the whole name.
    if (box.high < 22 || room < paper.wideOf(name.length <= 4 ? name : '${name.substring(0, 3)}…')) continue;
    labels.add(Label(box.x + 8, box.y + 18, paper.cutTo(name, room), 'start', ink: ink));
    if (box.high >= 40 && paper.wideOf(amount) <= room) labels.add(Label(box.x + 8, box.y + 34, amount, 'start', ink: ink, isCalm: true));
  }
  return Plot(
    width: width, height: height, labels: labels, shapes: [for (final one in all) Drawn('bars', block(one.box), colour: one.paint.fill)],
    hits: () => [
      for (final (:tile, :box, paint: _) in all)
        Hit(
          area: box, at: (x: box.x + box.wide / 2, y: box.y + math.min(box.high / 2, 40)), choose: () => ChosenBox(box),
          tell: () => (head: wordIn(names, tile.up), rows: factsOf(tile.said, written)),
        ),
    ],
  );
}

/// Puts them into rows along the shorter side of what is still free, so that no box is much longer
/// than it is wide (Bruls, Huizing and van Wijk, "Squarified Treemaps").
List<(Item, Box)> _placed(List<Item> tiles, Box free) {
  final done = <(Item, Box)>[];
  var left = tiles;
  while (left.isNotEmpty) {
    final all = left.fold(0.0, (sum, tile) => sum + tile.value), side = math.min(free.wide, free.high), other = math.max(free.wide, free.high);
    double sumOf(int count) => left.take(count).fold(0.0, (sum, tile) => sum + tile.value);

    /// The worst of the first few: how much longer than wide it is.
    double worst(int count) {
      final sum = sumOf(count), thick = sum / all * other;
      return left.take(count).fold(0.0, (worst, tile) {
        final long = tile.value / sum * side;
        return math.max(worst, math.max(long / thick, thick / long));
      });
    }

    var count = 1;
    while (count < left.length && worst(count + 1) <= worst(count)) {
      count += 1;
    }
    final sum = sumOf(count), thick = sum / all * other, isColumn = free.wide >= free.high;
    final (:x, :y, :wide, :high) = free;
    var at = isColumn ? y : x;
    for (final tile in left.take(count)) {
      final long = tile.value / sum * side;
      done.add((tile, isColumn ? boxAt(x, at, thick, long) : boxAt(at, y, long, thick)));
      at += long;
    }
    free = isColumn ? boxAt(x + thick, y, wide - thick, high) : boxAt(x, y + thick, wide, high - thick);
    left = left.sublist(count);
  }
  return done;
}
