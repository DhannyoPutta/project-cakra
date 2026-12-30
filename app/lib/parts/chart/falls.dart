// A waterfall: each bar begins where the one before it ended.

import 'dart:math' as math;

import 'axes.dart';
import 'figure.dart';
import 'format.dart';
import 'lengths.dart' show thinLine;
import 'numbers.dart';
import 'paper.dart';
import 'paths.dart';
import 'plot.dart';
import 'words.dart';

/// Above the bars, for the number of the highest one.
const _top = 20.0, _line = 14.0, _widest = 40.0;

/// With fewer letters, nobody knows which name was cut.
const _shortest = 6;

Drawing fallsOf(Chart chart, Mark mark, Paper paper, double width, double height) {
  final across = chart.across, series = chart.series, finish = chart.finish, falls = mark.items('falls');
  if (!across.isWords || falls.isEmpty) return nothing;
  final written = finish.format == null ? numberWords : numberFormat(finish.format!), names = across.words;
  final (:ticks, :words, :from, :to) = upOf(chart.up, [0, for (final one in falls) ...[one.from, one.to]], hasBars: true);
  final right = width - math.max(38, paper.widestOf(words) + 8);
  final (:xOf, :slot, from: _, to: _) = acrossOf(across, const [], right);

  final longest = paper.widestOf(names), room = 2 * slot - 4;
  // Side by side, or else every second one a line lower.
  final isOneLine = longest <= slot - 4, isTwoLines = !isOneLine && room >= _shortest * paper.wideOf('n');
  final bottom = height - 22;
  final below = isOneLine || isTwoLines
      ? [
          for (final (i, word) in names.indexed)
            () {
              final own = paper.cutTo(word, isOneLine ? longest : room), half = paper.wideOf(own) / 2;
              return Label(math.min(width - half, math.max(half, xOf(i.toDouble()))), bottom + 18 + (isTwoLines && i.isOdd ? _line : 0), own, 'middle');
            }(),
        ]
      : belowOf(across, const [], paper, from: 0, to: names.length - 1, slot: slot, right: right, y: bottom + 18, middleOf: xOf, placeOf: (at, _) => wordIn(names, at.toInt()));

  final yOf = scaleOf(from, to, bottom, _top), thick = math.max(1.0, math.min(_widest, slot * 0.7));
  Box boxOf(Item one) {
    final (:x, :y, :wide, :high) = between(xOf(one.at) - thick / 2, thick, yOf(one.from), yOf(one.to));
    // Also what changes nothing has its place.
    return boxAt(x, y, wide, math.max(1, high));
  }

  String colourOf(Item one) => inkOf(one.series < series.length ? series[one.series].colour : 'blue');
  final links = [
    for (var i = 0; i + 1 < falls.length; i++) 'M${spot(xOf(falls[i].at) + thick / 2, yOf(falls[i].to))}H${plain(short(xOf(falls[i + 1].at) - thick / 2))}',
  ];
  String wordsOf(Item one) => one.series == 2 ? written(one.to) : '${one.to > one.from ? '+' : ''}${written(one.to - one.from)}';
  // All or none, or only small changes would have one. The box beside the pointer has them too.
  final isRoom = falls.every((one) => paper.wideOf(wordsOf(one)) <= slot + 4);
  return Plot(
    width: width, height: height + (isTwoLines ? _line : 0), right: right, top: _top, bottom: bottom,
    lines: [if (finish.hasGrid) for (final tick in ticks) yOf(tick)],
    labels: [
      for (final (i, tick) in ticks.indexed) Label(width, yOf(tick) + 4.5, words[i], 'end'),
      ...below,
      if (isRoom) for (final one in falls) Label(xOf(one.at), boxOf(one).y - 5, wordsOf(one), 'middle', isClear: true, isOver: true),
    ],
    shapes: [
      Drawn('whiskers', links.join(), colour: thinLine),
      for (final MapEntry(key: colour, value: own) in grouped(falls, colourOf).entries) Drawn('bars', [for (final one in own) block(boxOf(one))].join(), colour: colour),
    ],
    hits: () => [
      for (final one in falls)
        () {
          final box = boxOf(one);
          return Hit(
            area: boxAt(xOf(one.at) - slot / 2, 0, slot, height + _line), at: topOf(box), choose: () => ChosenBox(box),
            tell: () => (head: wordIn(names, one.at.toInt()), rows: factsOf(one.said, written)),
          );
        }(),
    ],
  );
}
