// A cell for each day, in weeks from left to right with Monday on top.

import 'dart:math' as math;

import 'figure.dart';
import 'format.dart';
import 'numbers.dart';
import 'paper.dart';
import 'paths.dart';
import 'plot.dart';
import 'scaled.dart' show day;
import 'words.dart';

/// For the names of the days, and those of the months.
const _left = 34.0, _top = 18.0;

/// From one cell to the next. Two rows are as high as the name of a day at least.
const _least = 11.0, _most = 20.0, _room = 2.0;

/// So that there are fewer colours than amounts, and more than anybody can tell apart.
const _steps = 60;

/// From 0 for Monday. The first day of 1970 was a Thursday. Dart gives no rest below zero.
double _weekdayOf(double at) => (at / day + 3) % 7;
String _shortDay(int number) => days[number % 7].substring(0, 3);

Drawing calendarOf(Chart chart, Mark mark, Paper paper, double width) {
  final all = mark.items('days'), ramp = mark.ramp!, finish = chart.finish;
  if (all.isEmpty) return nothing;
  final written = finish.format == null ? numberWords : numberFormat(finish.format!);
  final first = all.first.at - _weekdayOf(all.first.at) * day;
  int weekOf(double at) => ((at - first) / day / 7).floor();
  final wide = math.min(_most, (width - _left) / (weekOf(all.last.at) + 1)), high = math.max(_least, wide);
  Box boxOf(Item one) => boxAt(_left + weekOf(one.at) * wide, _top + _weekdayOf(one.at) * high, wide - math.min(_room, wide / 4), high - _room);
  final amounts = finish.amounts ?? const Amounts({}), end = math.max(ramp.to, ramp.from + double.minPositive);
  String fillOf(double value) {
    final share = ramp.to > ramp.from ? rounded((value - ramp.from) / (ramp.to - ramp.from) * _steps) / _steps : 0;
    return paper.amountIn(ramp.from, end, amounts, ramp.from + share * (ramp.to - ramp.from)).fill;
  }

  final height = _top + 7 * high;
  // Only an edge, because the colour of 0 would say that somebody counted.
  final missing = [
    for (final one in all)
      if (one.maybe('value') == null) if (boxOf(one) case (:final x, :final y, :final wide, :final high)) block(boxAt(x + 0.5, y + 0.5, math.max(0.5, wide - 1), high - 1)),
  ];
  return Plot(
    width: width, height: height,
    shapes: [
      for (final MapEntry(key: colour, value: own) in grouped([for (final one in all) if (one.maybe('value') != null) one], (one) => fillOf(one.value)).entries)
        Drawn('bars', [for (final one in own) block(boxOf(one))].join(), colour: colour),
      if (missing.isNotEmpty) Drawn('hollow', missing.join(), colour: 'gridStrong', thick: 1),
    ],
    labels: [
      for (final at in const [0, 2, 4, 6]) Label(0, _top + at * high + (high - _room) / 2 + 4.5, _shortDay(at + 1), 'start'),
      ..._monthsOf([for (final one in all) one.at], (at) => _left + weekOf(at) * wide, width, paper),
    ],
    hits: () => [
      for (final one in all)
        () {
          final box = boxOf(one);
          return Hit(
            area: box, at: topOf(box), choose: () => ChosenBox(box),
            tell: () => (head: '${_shortDay(_weekdayOf(one.at).toInt() + 1)}, ${timeWords(one.at, true)}', rows: factsOf(one.said, written)),
          );
        }(),
    ],
  );
}

/// Above the week in which each month begins, as far as there is room. January says its year.
List<Label> _monthsOf(List<double> ats, Scale xOf, double width, Paper paper) {
  var end = double.negativeInfinity;
  final hasYears = yearOf(ats.first) != yearOf(ats.last), labels = <Label>[];
  final begins = [for (final (i, at) in ats.indexed) if (i == 0 || dateOf(at).day == 1) at];
  for (final (i, at) in begins.indexed) {
    final month = dateOf(at).month - 1, x = xOf(at);
    final words = '${months[month].substring(0, 3)}${hasYears && month == 0 ? ' ${plain(yearOf(at))}' : ''}', wide = paper.wideOf(words);
    // The first one can have only a few days, and then the next one matters more.
    final isCut = i == 0 && begins.length > 1 && xOf(begins[1]) < x + wide + 4;
    if (isCut || x < end + 4 || x + wide > width) continue;
    end = x + wide;
    labels.add(Label(x, 11, words, 'start'));
  }
  return labels;
}
