// Lying bars: a name on the left, a bar for each series or a line with a dot, and its number behind it.

import 'dart:math' as math;

import 'figure.dart';
import 'format.dart';
import 'numbers.dart';
import 'paper.dart';
import 'paths.dart';
import 'plot.dart';
import 'signs.dart';
import 'words.dart';

/// Above the first one.
const _top = 6.0;

/// From one row to the next. Many get less room.
double rowOf(int rows) => rows <= 12 ? 27 : 20;

/// The same for bars of several series below each other: how high each is, the room to the next one,
/// and that to the next row.
const _several = (thick: 11.0, room: 2.0, between: 12.0);

/// Half as wide as a dot.
const dotSize = 5.0;

/// Between two dots, or from nothing to one.
const thinLine = 'tagEdge';

/// For the names on the left.
double roomFor(List<String> words, double width, Paper paper) => math.min(width * 0.4, math.max(48, paper.widestOf(words) + 14));

/// `own` is its place among those of the same row.
typedef _Length = ({Item item, int up, double value, int own, int series});

Drawing lengthsOf(Chart chart, Paper paper, double width) {
  final across = chart.across, up = chart.up, series = chart.series, finish = chart.finish, marks = chart.marks;
  final bars = [for (final mark in marks) if (mark.is_ == 'lengths' || mark.is_ == 'drops') mark], isDots = bars.any((mark) => mark.is_ == 'drops');
  final List<_Length> all = [for (final (own, mark) in bars.indexed) for (final one in mark.items('lengths')) (item: one, up: one.up, value: one.value, own: own, series: mark.series)];
  if (!up.isWords || all.isEmpty) return nothing;
  final reaches = [for (final mark in marks) if (mark.is_ == 'reaches') for (final one in mark.items('reaches')) (up: one.up, from: one.from, to: one.to)];
  final written = finish.format == null ? numberWords : numberFormat(finish.format!), names = up.words, tints = finish.tints;
  final isAlone = bars.length == 1, step = isAlone ? 0.0 : _several.thick + _several.room;
  final row = isAlone ? rowOf(names.length) : bars.length * step - _several.room + _several.between;
  final thick = isAlone ? rounded(row * 0.67).toDouble() : _several.thick;
  final left = roomFor(names, width, paper), behind = paper.widestOf([for (final one in all) written(one.value)]) + 10 + (isDots ? dotSize : 0);
  final ends = [
    0.0, for (final one in all) one.value, for (final (up: _, :from, :to) in reaches) ...[from, to],
    if (across.isNumber) ...[across.from ?? 0, across.to ?? 0],
  ];
  final low = least(ends), high = most(ends), isFlat = low == high, xOf = scaleOf(low, high, left, math.max(left + 20, width - behind));
  double middleOf(int at) => _top + (at + 0.5) * row;
  Box boxOf(_Length one) {
    final (from, to) = isFlat ? (left, left) : (xOf(0), xOf(one.value));
    return boxAt(math.min(from, to), middleOf(one.up) - ((bars.length - 1) * step + thick) / 2 + one.own * step, (to - from).abs(), thick);
  }

  Spot dotOf(_Length one) => (x: isFlat ? left : xOf(one.value), y: middleOf(one.up));
  final height = _top + names.length * row;
  return Plot(
    width: width, height: height,
    labels: [
      for (final at in {for (final one in all) one.up}) Label(0, middleOf(at) + 4.5, paper.cutTo(wordIn(names, at), left - 8), 'start'),
      for (final one in all)
        () {
          final box = boxOf(one), end = most([box.x + box.wide, for (final (:up, from: _, :to) in reaches) if (up == one.up) xOf(to)]);
          return Label(end + (isDots ? dotSize : 0) + 6, box.y + box.high / 2 + 4.5, written(one.value), 'start', isClear: one.own == 0);
        }(),
    ],
    shapes: [
      if (isDots) Drawn('whiskers', [for (final one in all) 'M${spot(isFlat ? left : xOf(0), middleOf(one.up))}H${plain(short(dotOf(one).x))}'].join(), colour: thinLine),
      for (final MapEntry(key: colour, value: own) in grouped(all, (one) => inkOf(tints?[one.up] ?? series[one.series].colour)).entries)
        Drawn('bars', [for (final one in own) isDots ? circlePath(dotOf(one), dotSize) : block(boxOf(one))].join(), colour: colour),
      if (reaches.isNotEmpty) Drawn('reaches', [for (final (:up, :from, :to) in reaches) 'M${spot(xOf(from), middleOf(up))}H${plain(short(xOf(to)))}'].join()),
    ],
    hits: () => [
      for (final one in inOrder(all, (a, b) => a.up == b.up ? a.own - b.own : a.up - b.up))
        () {
          final box = boxOf(one), high = row / bars.length;
          return Hit(
            area: boxAt(0, _top + one.up * row + one.own * high, width, high), at: isDots ? dotOf(one) : topOf(box),
            choose: () => isDots ? ChosenPath(circlePath(dotOf(one), dotSize)) : ChosenBox(box), tell: () => (head: wordIn(names, one.up), rows: factsOf(one.item.said, written)),
          );
        }(),
    ],
  );
}
