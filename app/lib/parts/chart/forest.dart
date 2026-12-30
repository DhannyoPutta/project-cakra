// Estimates below each other, each on the range where the true one could be, and what all say
// together as a diamond.

import 'dart:math' as math;

import 'axes.dart';
import 'figure.dart';
import 'format.dart';
import 'lengths.dart' show roomFor;
import 'numbers.dart';
import 'paper.dart';
import 'paths.dart';
import 'plot.dart';
import 'words.dart';

const _top = 4.0, _row = 22.0;

/// Above the overall result, if it is the last one.
const _apart = 4.0;

/// For the numbers below.
const _below = 22.0;

/// Half as wide as the square on a range, and half as high as the diamond.
const _square = 4.0, _diamond = 6.0;
const _clear = 'text';

Drawing forestOf(Chart chart, Mark mark, Paper paper, double width) {
  final up = chart.up, series = chart.series, finish = chart.finish, estimates = mark.items('estimates'), isRatio = mark.flag('is_ratio');
  if (!up.isWords || estimates.isEmpty) return nothing;
  final written = finish.format == null ? numberWords : numberFormat(finish.format!), names = up.words;

  /// Where nothing differs.
  final same = isRatio ? 1.0 : 0.0;
  bool isOverall(Item one) => one.flag('is_overall');
  String wordsOf(Item one) => '${!isRatio && one.value > 0 ? '+' : ''}${written(one.value)}';
  final left = roomFor(names, width, paper), right = math.max(left + 20, width - paper.widestOf(estimates.map(wordsOf)) - 12);
  final low = least([same, for (final one in estimates) one.from]), high = most([same, for (final one in estimates) one.to]);
  final Scale xOf = low == high ? (_) => (left + right) / 2 : placed(isRatio, low, high, left + _square, right - _square);
  // Somebody can have put the overall one elsewhere.
  double apart(Item one) => isOverall(one) && one.up == names.length - 1 ? _apart : 0;
  final height = _top + names.length * _row + most(estimates.map(apart));
  double middleOf(Item one) => _top + (one.up + 0.5) * _row + apart(one);
  final tints = finish.tints, index = mark.series, own = index < series.length ? series[index].colour : 'blue';
  String diamond(Item one) {
    final y = middleOf(one), x = xOf(one.value);
    // Also if its range has no width.
    return 'M${spot(math.min(xOf(one.from), x - 1), y)}L${spot(x, y - _diamond)}L${spot(math.max(xOf(one.to), x + 1), y)}L${spot(x, y + _diamond)}Z';
  }

  String square(Item one) => block(boxAt(xOf(one.value) - _square, middleOf(one) - _square, 2 * _square, 2 * _square));

  final ticks = isRatio ? _timesIn(low, high) : ticksIn(low, high, 4);
  final numbers = finish.format == null && !isRatio ? tickWords(ticks) : [for (final tick in ticks) written(tick)];
  // The words for no difference come first, and a number that has no room beside them is left out.
  final below = <({double x, double half, String words})>[];
  for (final (at, words) in [(same, 'the same'), for (final (i, at) in ticks.indexed) if (at != same) (at, numbers[i])]) {
    final half = paper.wideOf(words) / 2, x = math.min(width - half, math.max(half, xOf(at)));
    if (below.every((one) => (one.x - x).abs() >= one.half + half + 6)) below.add((x: x, half: half, words: words));
  }
  return Plot(
    width: width, height: height + _below, bottom: height,
    labels: [
      for (final one in estimates) ...[
        // A strong one, like the title of the card.
        Label(0, middleOf(one) + 4.5, paper.cutTo(wordIn(names, one.up), left - 8), 'start', ink: isOverall(one) ? _clear : null),
        Label(width, middleOf(one) + 4.5, wordsOf(one), 'end', isClear: true, ink: isOverall(one) ? _clear : null),
      ],
      for (final (:x, half: _, :words) in below) Label(x, height + 18, words, 'middle'),
    ],
    shapes: [
      Drawn('rule', 'M${plain(short(xOf(same)))},0V${plain(short(height))}', colour: 'seriesGrey'),
      for (final MapEntry(key: colour, value: own) in grouped([for (final one in estimates) if (!isOverall(one)) one], (one) => inkOf(tints?[one.up] ?? own)).entries) ...[
        Drawn('whiskers', [for (final one in own) 'M${spot(xOf(one.from), middleOf(one))}H${plain(short(xOf(one.to)))}'].join(), colour: colour),
        Drawn('bars', own.map(square).join(), colour: colour),
      ],
      for (final one in estimates) if (isOverall(one)) Drawn('bars', diamond(one), colour: inkOf(tints?[one.up] ?? _clear)),
    ],
    hits: () => [
      for (final one in estimates)
        Hit(
          area: boxAt(0, middleOf(one) - _row / 2, width, _row), at: (x: xOf(one.value), y: middleOf(one) - _square),
          choose: () => ChosenPath(isOverall(one) ? diamond(one) : square(one)), tell: () => (head: wordIn(names, one.up), rows: factsOf(one.said, written)),
        ),
    ],
  );
}

/// Round numbers on a scale where twice as much is as far from 1 as half of it. Of many, only every
/// tenfold.
List<double> _timesIn(double low, double high) {
  final all = [
    for (var power = log10(low).floor(); power <= log10(high).ceil(); power++)
      for (final one in const [1, 2, 5])
        if (tidy(one * powerOf(power)) case final time when time >= low && time <= high) time,
  ];
  if (all.length <= 5) return all;
  final tens = [for (final one in all) if (log10(one) == log10(one).roundToDouble()) one], every = (tens.length / 5).ceil();
  return [for (final one in tens) if (log10(one).round() % every == 0) one];
}
