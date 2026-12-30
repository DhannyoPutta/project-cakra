// Lying bars from one time to another.

import 'dart:math' as math;

import 'figure.dart';
import 'format.dart';
import 'numbers.dart';
import 'paper.dart';
import 'paths.dart';
import 'plot.dart';
import 'scaled.dart' show day;
import 'words.dart';

const _minute = 60000.0, _hour = 60 * _minute;

/// Above the first row, also for the word above the line of today.
const _top = 14.0, _below = 22.0, _thick = 18.0;

/// From one row to the next. Many get less room.
double _rowOf(int rows) => rows <= 12 ? 25 : 20;

/// A very short one can be seen too.
const _narrowest = 2.0;

Drawing timelineOf(Chart chart, Paper paper, double width, DateTime now) {
  final across = chart.across, up = chart.up, series = chart.series, finish = chart.finish, tints = finish.tints;
  final all = [
    for (final mark in chart.marks) if (mark.is_ == 'spans') for (final one in mark.items('spans')) (item: one, up: one.up, from: one.from, to: one.to, series: mark.series),
  ];
  if (!up.isWords || all.isEmpty) return nothing;
  final names = up.words, low = least(all.map((one) => one.from)), high = most(all.map((one) => one.to));
  final row = _rowOf(names.length), thick = math.min(_thick, row - 4), left = math.min(width * 0.4, math.max(48.0, paper.widestOf(names) + 14));
  final xOf = scaleOf(low, high == low ? low + _hour : high, left, width - 4), bottom = _top + names.length * row;
  String colourOf(int up, int index) => inkOf(tints?[up] ?? series[index].colour);
  Box boxOf(int up, double from, double to) => boxAt(xOf(from), _top + (up + 0.5) * row - thick / 2, math.max(_narrowest, xOf(to) - xOf(from)), thick);
  final (:ticks, :words) = _ticksAt(low, high, math.max(2, ((width - left) / 46).floor()));
  // The day of whoever looks at it, and not that in Greenwich.
  final moment = now.millisecondsSinceEpoch.toDouble() + now.timeZoneOffset.inMinutes * _minute;
  final isDay = across.is_ == 'time' && across.isDay, today = isDay ? (moment / day).floor() * day : moment;
  final wantsToday = chart.marks.any((mark) => mark.is_ == 'today'), isToday = wantsToday && today >= low && today <= high;
  final x = xOf(today), isRight = x + 5 + paper.wideOf('today') <= width;
  return Plot(
    width: width, height: bottom + _below, top: 4, bottom: bottom,
    says: !wantsToday || isToday ? null : today < low ? 'today is before all of them' : 'today is after all of them',
    shapes: [
      Drawn('line', [for (final tick in ticks) 'M${plain(short(xOf(tick)))},8V${plain(bottom)}'].join(), colour: 'gridStrong', thick: 1),
      for (final MapEntry(key: colour, value: own) in grouped(all, (one) => colourOf(one.up, one.series)).entries)
        Drawn('bars', [for (final one in own) block(boxOf(one.up, one.from, one.to))].join(), colour: colour),
      if (isToday) Drawn('rule', 'M${plain(short(x))},4V${plain(bottom)}'),
    ],
    labels: [
      for (final (i, words) in names.indexed) Label(0, _top + (i + 0.5) * row + 4.5, paper.cutTo(words, left - 8), 'start'),
      for (final (i, tick) in ticks.indexed) Label(math.min(width - paper.wideOf(words[i]) / 2, xOf(tick)), bottom + _below - 6, words[i], 'middle'),
      if (isToday) Label(isRight ? x + 5 : x - 5, 10, 'today', isRight ? 'start' : 'end', isClear: true),
    ],
    hits: () => [
      for (final (:item, :up, :from, :to, series: index) in inOrder(all, (one, other) => one.up == other.up ? one.from.compareTo(other.from) : one.up - other.up))
        () {
          final box = boxOf(up, from, to);
          return Hit(
            area: boxAt(box.x, _top + up * row, box.wide, row), at: (x: math.min(box.x + box.wide / 2, width - 30), y: box.y), choose: () => ChosenBox(box),
            tell: () => (head: wordIn(names, up), rows: [if (series.length > 1) fact(series[index].name, '', colourOf(up, index)), ...factsOf(item.said)]),
          );
        }(),
    ],
    newest: () => [Said.of('', '${timeWords(low, isDay)} to ${timeWords(isDay ? high - day : high, isDay)}')],
  );
}

/// Round places in time, at most so many, and what each is called.
({List<double> ticks, List<String> words}) _ticksAt(double low, double high, int many) {
  final span = high - low;
  final step = [
    for (final minutes in const [1, 5, 15, 30]) minutes * _minute, for (final hours in const [1, 2, 3, 6, 12]) hours * _hour, for (final days in const [1, 2, 7, 14]) days * day,
  ].where((step) => span / step <= many).firstOrNull;
  if (step != null) {
    // Weeks from the first day, because a plan mostly begins with its week.
    final from = step > day ? (low / day).ceil() * day : (low / step).ceil() * step;
    final ticks = [for (var i = 0; from + i * step <= high; i++) from + i * step];
    if (ticks.isEmpty) return (ticks: [low], words: [timeFormat('%H:%M:%S')(low)]);
    final date = timeFormat('%-d %b'), clock = timeFormat('%H:%M');
    return (ticks: ticks, words: [for (final tick in ticks) (tick % day == 0 ? date : clock)(tick)]);
  }
  final each = const [1, 2, 3, 6, 12, 24, 60, 120, 240, 600, 1200].where((months) => span / (months * 30.4 * day) <= many).firstOrNull ?? 12000;
  final start = dateOf(math.max(-8.6e15, low)), ticks = <double>[];
  for (var month = ((start.year * 12 + start.month - 1 + (start.day > 1 ? 1 : 0)) / each).ceil() * each; ticks.length <= many; month += each) {
    final at = _monthAt(month);
    if (at == null || at > high) break;
    ticks.add(at);
  }
  final year = timeFormat('%Y'), name = timeFormat('%b');
  return (ticks: ticks, words: [for (final tick in ticks) (dateOf(tick).month == 1 ? year : name)(tick)]);
}

/// So many months after the year 0, or nothing after the last time of a calendar.
double? _monthAt(int month) {
  final year = (month / 12).floor();
  if (year.abs() > 275760) return null;
  final at = DateTime.utc(year, month % 12 + 1).millisecondsSinceEpoch.toDouble();
  return at.abs() > lastTime ? null : at;
}
