// How numbers, days and values are written in a chart, and which numbers stand beside it.

import 'dart:math' as math;

import '../../core/door.dart';
import 'figure.dart';
import 'numbers.dart';

typedef Written = String Function(double value);

/// One line of the box beside the pointer.
typedef Fact = ({String name, String words, String? colour});

/// What that box says.
typedef Told = ({String head, List<Fact> rows});

Fact fact(String name, String words, [String? colour]) => (name: name, words: words, colour: colour);

/// A number that somebody reads.
String numberWords(double value) {
  final size = value.abs();
  if (value != 0 && (size >= 1e15 || size < 1e-6)) return value.toStringAsExponential(2);
  return size < 1 ? write(value, significant: 3) : write(value, digits: 2);
}

/// One from left to right can be a year, so it has no commas.
String placeWords(double value) {
  final size = value.abs();
  // Of a very small one, six digits would leave little or nothing.
  if (size >= 1e15 || size < 1e-4) return numberWords(value);
  return write(value, isGrouped: false, digits: 6);
}

String percentWords(double percent) {
  // Nobody may read all or nothing where it is only nearly so.
  if (percent > 0 && percent < 0.1) return 'under 0.1%';
  if (percent < 100 && percent > 99.9) return 'over 99.9%';
  return '${write(percent, digits: percent == 0 || percent == 100 ? 0 : 1)}%';
}

/// The same where there is little room.
String shortPercentWords(double percent) {
  if (percent > 0 && percent < 1) return '<1%';
  return percent < 100 && percent > 99 ? '>99%' : '${plain(nearest(percent))}%';
}

/// The word at a place, or nothing.
String wordIn(List<String> words, int at) => at >= 0 && at < words.length ? words[at] : '';

const months = ['January', 'February', 'March', 'April', 'May', 'June', 'July', 'August', 'September', 'October', 'November', 'December'];

/// The farthest time from 1970 that a calendar here knows.
const lastTime = 8.64e15;
DateTime dateOf(double time) => DateTime.fromMillisecondsSinceEpoch(time.truncate(), isUtc: true);

/// `28 November 2026`, and with the time if it is not only about days. The year can be left out
/// where all have the same. With `isFine`, it says parts of a second too.
String timeWords(double time, bool isDay, {bool hasYear = true, bool isFine = false}) {
  if (time.abs() > lastTime) return placeWords(time);
  final at = dateOf(time);
  final day = '${at.day} ${months[at.month - 1]}${hasYear ? ' ${at.year}' : ''}';
  if (isDay) return day;
  String two(int number) => '$number'.padLeft(2, '0');
  final minutes = '${two(at.hour)}:${two(at.minute)}', clock = '$minutes:${two(at.second)}';
  // A `DateTime` was made with whole milliseconds, and a sound needs more.
  final part = !isFine
      ? ''
      : math.min(999.999, (time.remainder(1000) + 1000).remainder(1000)).toStringAsFixed(3).padLeft(7, '0').replaceFirst('.', '').replaceFirst(RegExp(r'0+$'), '');
  if (part != '') return '$day, $clock.$part';
  return '$day, ${at.second == 0 ? minutes : clock}';
}

double yearOf(double time) => time.abs() > lastTime ? time : dateOf(time).year.toDouble();

double _of(Json value, String name) => (value[name] as num).toDouble();
String _sharesOf(Json value) => _of(value, 'all') == 0 ? 'none' : percentWords(_of(value, 'count') / _of(value, 'all') * 100);

/// A count of rows stays as it is, whatever somebody wants for the values.
String _countOf(Json value, Written own) => [for (final name in ['count', 'all']) (value['is_amount'] == true ? own : numberWords)(_of(value, name))].join(' of ');

/// In a sentence or a cell. `own` is how somebody wants the values to be written.
String valueWords(Object value, [Written own = numberWords]) => switch (value) {
  final String words => words,
  final num number => own(number.toDouble()),
  {'rows': final num rows} => numberWords(rows.toDouble()),
  {'percent': final num percent} => percentWords(percent.toDouble()),
  {'from': final num from, 'to': final num to} => '${own(from.toDouble())} to ${own(to.toDouble())}',
  {'time': final num time} => timeWords(time.toDouble(), value['is_day'] == true, isFine: true),
  _ => '${_countOf(value as Json, own)} (${_sharesOf(value)})',
};

/// `1 row` and `1,200 rows`
String countWords(num count, String one) => '${numberWords(count.toDouble())} $one${count == 1 ? '' : 's'}';

/// The rows of the box beside the pointer. A percentage always comes with its count.
List<Fact> rowsOf(Said said, [Written own = numberWords]) {
  final Said(:name, :value) = said;
  if (value case {'count': num _, 'of': final String of}) return [fact(name, _countOf(value as Json, own)), fact('Share of $of', _sharesOf(value))];
  return [fact(name, valueWords(value, own))];
}

List<Fact> factsOf(Iterable<Said> said, [Written own = numberWords]) => [for (final one in said) ...rowsOf(one, own)];

/// Three or four round numbers around these two, or as many as `many` allows.
List<double> ticksOf(double low, double high, {int many = 3}) {
  // Also if only the last digits differ, as with 0.3 and 0.1 + 0.2.
  if (high - low <= math.max(low.abs(), high.abs()) * 1e-10) {
    if (low == 0) return [0, 1];
    (low, high) = low > 0 ? (0, high) : (low, 0);
  }
  final span = high - low;
  if (!span.isFinite || span < 1e-300) return [low, high];
  for (final unit in _unitsOf(span / many)) {
    // Not one more because of the last digit of a fraction.
    final from = (low / unit + 1e-9).floor(), to = (high / unit - 1e-9).ceil();
    if (to - from <= many) return _steps(from, to, unit);
  }
  return [low, high];
}

/// A few round numbers from exactly one to the other, or those between them if that is not possible.
List<double> ticksFrom(double low, double high) {
  final span = high - low;
  if (!span.isFinite || span < 1e-300) return [low, high];
  bool isRound(double one) => (one - one.roundToDouble()).abs() < 1e-9;
  final size = powerOf(tenOf(span));
  // The widest steps that meet both ends, and at least two of them.
  final units = inOrder([for (final one in const [5, 4, 3, 2.5, 2, 1]) ...[one * size, one * size / 10]], (a, b) => b.compareTo(a));
  final unit = units.where((unit) => span / unit > 1.5 && span / unit < 5.5 && isRound(low / unit) && isRound(high / unit)).firstOrNull;
  return unit == null ? ticksIn(low, high, 5) : _steps(rounded(low / unit), rounded(high / unit), unit);
}

/// Round numbers between these two, at most so many.
List<double> ticksIn(double low, double high, int many, {bool isWhole = false}) {
  final span = high - low;
  if (!span.isFinite || span < 1e-300 || many < 2) return [];
  for (final unit in _unitsOf(span / many)) {
    if (isWhole && unit < 1) continue;
    final from = (low / unit - 1e-9).ceil(), to = (high / unit + 1e-9).floor();
    if (to - from < many) return _steps(from, to, unit);
  }
  return [];
}

List<double> _unitsOf(double least) => [for (final one in const [1, 2, 2.5, 5, 10, 20]) one * powerOf(tenOf(least))];
List<double> _steps(int from, int to, double unit) => [for (var i = from; i <= to; i++) tidy(i * unit)];

/// All in the same way, with as many digits as it takes to tell them apart.
List<String> tickWords(List<double> ticks) {
  if (ticks.isEmpty) return [];
  final large = most(ticks.map((tick) => tick.abs())), isFar = large >= 1e15 || large < 1e-4;
  List<String> words(int digits) => [
    for (final tick in ticks)
      if (isFar) tick == 0 ? '0' : tick.toStringAsExponential(digits - 1)
      else if (large >= 10000) write(tick, isShort: true, digits: digits)
      else write(tick, digits: digits + 4),
  ];
  var digits = 2;
  while (digits < 16 && words(digits).toSet().length < ticks.length) {
    digits += 1;
  }
  return words(digits);
}
