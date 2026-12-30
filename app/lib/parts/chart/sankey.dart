// Where things go: places in stages from left to right, and bands between them as wide as their
// amounts.

import 'dart:math' as math;

import 'closer.dart';
import 'figure.dart';
import 'format.dart';
import 'numbers.dart';
import 'paper.dart';
import 'paths.dart';
import 'plot.dart';
import 'words.dart';

/// Unless somebody wants it higher.
const _height = 160.0, _edge = 7.0;

/// How wide a place is.
const _wide = 9.0;

/// Between two places below each other. Names of very small ones have room then.
const _gap = 14.0;

/// With so many places in a stage, the chart gets higher.
const _row = 30.0;

/// Between a place and its name.
const _beside = 7.0;

/// So high it has to be for its amount below its name.
const _twoLines = 30.0;

/// What is very little can still be seen.
const _thinnest = 1.0;

/// So high is what the pointer has to meet at least.
const _thinHit = 5.0;

typedef _Place = ({Item item, int up, double value, int column, Box box});

Drawing sankeyOf(Chart chart, Mark mark, Paper paper, double width, double usual) {
  final up = chart.up, finish = chart.finish, tints = finish.tints, streams = mark.items('streams');
  final places = [for (final one in mark.items('places')) if (one.value > 0) (item: one, up: one.up, stage: one.number('stage'), value: one.value)];
  if (!up.isWords || places.isEmpty || streams.isEmpty) return nothing;
  final names = up.words, written = finish.format == null ? numberWords : numberFormat(finish.format!);
  final sorted = inOrder(places, (a, b) => a.stage == b.stage ? a.up - b.up : a.stage.compareTo(b.stage));
  final stages = [...grouped(sorted, (one) => one.stage).values];
  final height = math.max(finish.height == null ? _height : usual, stages.fold(0, (most, own) => math.max(most, own.length)) * _row);

  /// Pixels for one of the amount.
  final scale = least([for (final own in stages) _scaleOf([for (final one in own) one.value], height - 2 * _edge - (own.length - 1) * _gap)]);
  double highOf(double value) => math.max(_thinnest, value * scale);
  final step = stages.length > 1 ? (width - _wide) / (stages.length - 1) : 0.0;

  final boxes = <int, _Place>{};
  for (final (column, own) in stages.indexed) {
    var y = _edge;
    for (final (:item, :up, stage: _, :value) in own) {
      boxes[up] = (item: item, up: up, value: value, column: column, box: boxAt(column * step, y, _wide, highOf(value)));
      y += highOf(value) + _gap;
    }
  }
  String colourOf(_Place place) => inkOf(tints?[place.up] ?? place.item.colour);

  // On both sides, bands stand in the order of the places that they go to or come from.
  double nextIn(Map<int, double> side, int at, double value) {
    final y = side[at] ?? boxes[at]!.box.y;
    // Not `highOf`: many thin ones would go past the end of their place.
    side[at] = y + value * scale;
    return y;
  }

  final kept = inOrder([
    for (final one in streams) if ((boxes[one.from.toInt()], boxes[one.to.toInt()]) case (final from?, final to?)) (item: one, from: from, to: to),
  ], (a, b) => a.from.up == b.from.up ? a.to.up - b.to.up : a.from.up - b.from.up);
  final left = <int, double>{}, arrived = <int, double>{};
  final begins = [for (final one in kept) nextIn(left, one.from.up, one.item.value)];
  final bands = [
    for (final (i, (:item, :from, :to)) in kept.indexed)
      (
        item: item, from: from, to: to, colour: colourOf(from),
        band: _bandOf((x: from.box.x + _wide, y: begins[i]), (x: to.box.x, y: nextIn(arrived, to.up, item.value)), highOf(item.value)),
      ),
  ];

  final last = stages.length - 1;

  /// As wide as the name or the amount below it.
  double wideOf(_Place place) => math.max(paper.wideOf(wordIn(names, place.up)), highOf(place.value) > _twoLines ? paper.wideOf(written(place.value)) : 0);
  final labels = <Label>[];
  for (final place in boxes.values) {
    final (item: _, :up, :value, :column, :box) = place;
    final middle = box.y + box.high / 2;
    // Between the last two stages there are names from both sides, and some are at the same height.
    final others = [
      if (column >= last - 1)
        for (final other in boxes.values)
          if (other.column == (column == last ? last - 1 : last) && (other.box.y + other.box.high / 2 - middle).abs() < 2 * _gap) wideOf(other),
    ];
    final gap = (last == 0 ? width : step) - _wide - 2 * _beside;
    final room = others.isEmpty ? gap : math.max((gap - _beside) / 2, gap - _beside - most(others));
    final isRight = column < last || last == 0, x = isRight ? box.x + _wide + _beside : box.x - _beside, anchor = isRight ? 'start' : 'end';
    final isOneLine = box.high <= _twoLines;
    labels.add(Label(x, isOneLine ? middle + 4.5 : middle - 3, paper.cutTo(wordIn(names, up), room), anchor, isClear: true, isOver: true));
    if (!isOneLine) labels.add(Label(x, middle + 12, written(value), anchor, isClear: true, isOver: true));
  }
  return Plot(
    width: width, height: height, labels: labels,
    shapes: [
      for (final one in bands) Drawn('streams', one.band.path, colour: one.colour),
      for (final place in boxes.values) Drawn('bars', block(place.box), colour: colourOf(place)),
    ],
    // Each place, and what goes on from it.
    hits: () => [
      for (final place in boxes.values) ...[
        Hit(
          area: place.box, at: (x: place.box.x + _wide / 2, y: place.box.y + math.min(place.box.high / 2, 40)), choose: () => ChosenBox(place.box),
          tell: () => (head: wordIn(names, place.up), rows: factsOf(place.item.said, written)),
        ),
        for (final (:item, :from, :to, colour: _, band: (:path, :area, :isIn)) in bands)
          if (from.up == place.up)
            Hit(
              area: area, isIn: isIn, choose: () => ChosenPath(path), at: (x: area.x + area.wide / 2, y: area.y + area.high / 2),
              tell: () => (head: '${wordIn(names, from.up)} to ${wordIn(names, to.up)}', rows: factsOf(item.said, written)),
            ),
      ],
    ],
  );
}

/// Pixels for one of the amount, so that all of them fit into `room`, also those that are drawn
/// higher than they are.
double _scaleOf(List<double> values, double room) {
  final sorted = [...values]..sort();
  for (var i = 0; ; i++) {
    final scale = (room - i * _thinnest) / sorted.skip(i).fold(0.0, (sum, value) => sum + value);
    if (i == sorted.length - 1 || sorted[i] * scale >= _thinnest) return scale;
  }
}

/// A band that leaves and arrives level, and whether a point is on it.
({String path, Box area, bool Function(double x, double y) isIn}) _bandOf(Spot from, Spot to, double high) {
  final middle = (from.x + to.x) / 2;
  final path = 'M${spot(from.x, from.y)}C${spot(middle, from.y)} ${spot(middle, to.y)} ${spot(to.x, to.y)}'
      'V${plain(short(to.y + high))}C${spot(middle, to.y + high)} ${spot(middle, from.y + high)} ${spot(from.x, from.y + high)}Z';
  // Where the curve is, from 0 to 1 on its way: a curve of Bézier with these four points.
  double xOf(double at) => from.x + (to.x - from.x) * at * (1.5 - 1.5 * at + at * at);
  double yOf(double at) => from.y + (to.y - from.y) * at * at * (3 - 2 * at);
  return (
    path: path, area: boxAt(from.x, math.min(from.y, to.y), to.x - from.x, (to.y - from.y).abs() + high),
    isIn: (x, y) {
      // A thin one is easy to hit too.
      final upper = yOf(numberAt(xOf, x, 0, 1)), beside = math.max(0, (_thinHit - high) / 2);
      return y >= upper - beside && y <= upper + high + beside;
    },
  );
}
