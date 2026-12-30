// How numbers and days are written, as in `crates/cli/page/src/parts/chart/words.ts`. A browser has
// `Intl.NumberFormat` for this, and Dart alone has nothing.

import 'dart:math';

/// The shortest digits that mean this number, and how many of them stand before the point.
(String, int) _digitsOf(double value) {
  final [plain, ...power] = value.toString().split('e');
  final [whole, ...part] = plain.split('.');
  final all = '$whole${part.join()}';
  final first = all.indexOf(RegExp('[1-9]'));
  if (first < 0) return ('0', 1);
  final digits = all.substring(first).replaceAll(RegExp(r'0+$'), '');
  return (digits, whole.length - first + (power.isEmpty ? 0 : int.parse(power[0])));
}

/// Rounds what somebody reads, as `Intl` does: 1.005 with two digits is 1.01, although the number in
/// the computer is a little less.
String write(num number, {bool grouped = true, int digits = 2, int least = 0, int? significant}) {
  final value = number.toDouble();
  var (all, point) = _digitsOf(value.abs());
  final keep = significant ?? point + digits;
  if (keep < 0) {
    (all, point) = ('0', 1);
  } else if (all.length > keep) {
    final isUp = all.codeUnitAt(keep) >= 0x35;
    var kept = BigInt.parse('0${all.substring(0, keep)}');
    if (isUp) kept += BigInt.one;
    final now = kept.toString();
    if (kept == BigInt.zero) {
      (all, point) = ('0', 1);
    } else {
      point += now.length - keep;
      all = now;
    }
  }
  final whole = point <= 0 ? '0' : all.padRight(point, '0').substring(0, point);
  var part = point <= 0 ? '${'0' * -point}$all' : all.length > point ? all.substring(point) : '';
  part = part.replaceAll(RegExp(r'0+$'), '').padRight(least, '0');
  final words = grouped ? whole.replaceAllMapped(RegExp(r'\B(?=(\d{3})+$)'), (_) => ',') : whole;
  final said = part == '' ? words : '$words.$part';
  return value < 0 && said.contains(RegExp('[1-9]')) ? '-$said' : value < 0 ? '-0' : said;
}

/// `1.23e+4`, as in a browser.
String _power(double value, int digits) => value.toStringAsExponential(digits);

String numberWords(num number) {
  final value = number.toDouble();
  final size = value.abs();
  if (value != 0 && (size >= 1e15 || size < 1e-6)) return _power(value, 2);
  return size < 1 ? write(value, significant: 3) : write(value);
}

/// One from left to right can be a year, so it has no commas.
String placeWords(num number) {
  final value = number.toDouble();
  final size = value.abs();
  if (size >= 1e15 || size < 1e-4) return numberWords(value);
  return write(value, grouped: false, digits: 6);
}

String percentWords(double percent) {
  if (percent > 0 && percent < 0.1) return 'under 0.1%';
  if (percent < 100 && percent > 99.9) return 'over 99.9%';
  return '${write(percent, digits: percent == 0 || percent == 100 ? 0 : 1)}%';
}

const _months = ['January', 'February', 'March', 'April', 'May', 'June', 'July', 'August', 'September', 'October', 'November', 'December'];

String timeWords(double time, {required bool isDay, bool hasYear = true}) {
  if (time.abs() > 8.64e15) return placeWords(time);
  final at = DateTime.fromMillisecondsSinceEpoch(time.toInt(), isUtc: true);
  final day = '${at.day} ${_months[at.month - 1]}${hasYear ? ' ${at.year}' : ''}';
  if (isDay) return day;
  final clock = at.toIso8601String().split('T')[1];
  return '$day, ${clock.substring(0, clock.startsWith(':00', 5) ? 5 : 8)}';
}

int yearOf(double time) => DateTime.fromMillisecondsSinceEpoch(time.toInt(), isUtc: true).year;

/// A value of the core (`Val` in `figure.ts`).
String valueWords(Object? value, [String Function(num) own = numberWords]) => switch (value) {
  final String words => words,
  final num number => own(number),
  {'rows': final num rows} => numberWords(rows),
  {'percent': final num percent} => percentWords(percent.toDouble()),
  {'from': final num from, 'to': final num to} => '${own(from)} to ${own(to)}',
  {'time': final num time, 'is_day': final bool isDay} => timeWords(time.toDouble(), isDay: isDay),
  {'count': final num count, 'all': final num all} => '${numberWords(count)} of ${numberWords(all)} (${all == 0 ? 'none' : percentWords(count / all * 100)})',
  _ => '$value',
};

double _exactly(double value) => double.parse(value.toStringAsPrecision(14));
List<double> _steps(int from, int to, double unit) => [for (var i = from; i <= to; i++) _exactly(i * unit)];
Iterable<double> _units(double least) => [1, 2, 2.5, 5, 10, 20].map((one) => one * pow(10, (log(least) / ln10 + 1e-12).floor()).toDouble());

/// Three or four round numbers around these two.
List<double> ticksOf(double low, double high, [int most = 3]) {
  if (high - low <= max(low.abs(), high.abs()) * 1e-10) {
    if (low == 0) return [0, 1];
    (low, high) = low > 0 ? (0.0, high) : (low, 0.0);
  }
  final span = high - low;
  if (!span.isFinite || span < 1e-300) return [low, high];
  for (final unit in _units(span / most)) {
    final from = (low / unit + 1e-9).floor(), to = (high / unit - 1e-9).ceil();
    if (to - from <= most) return _steps(from, to, unit);
  }
  return [low, high];
}

/// Round numbers between these two, at most so many.
List<double> ticksIn(double low, double high, int most, {bool isWhole = false}) {
  final span = high - low;
  if (!span.isFinite || span < 1e-300 || most < 2) return [];
  for (final unit in _units(span / most)) {
    if (isWhole && unit < 1) continue;
    final from = (low / unit - 1e-9).ceil(), to = (high / unit + 1e-9).floor();
    if (to - from < most) return _steps(from, to, unit);
  }
  return [];
}

/// All in the same way, with as many digits as it takes to tell them apart.
List<String> tickWords(List<double> ticks) {
  final large = ticks.fold(0.0, (most, tick) => max(most, tick.abs()));
  final isFar = large >= 1e15 || large < 1e-4;
  String short(double tick, int digits) {
    for (final (size, letter) in const [(1e12, 'T'), (1e9, 'B'), (1e6, 'M'), (1e3, 'K')]) {
      if (tick.abs() >= size) return '${write(tick / size, digits: digits)}$letter';
    }
    return write(tick, digits: digits);
  }

  List<String> words(int digits) => [
    for (final tick in ticks)
      if (isFar) tick == 0 ? '0' : _power(tick, digits - 1) else if (large >= 10000) short(tick, digits) else write(tick, digits: digits + 4),
  ];
  var digits = 2;
  while (digits < 16 && words(digits).toSet().length < ticks.length) {
    digits += 1;
  }
  return words(digits);
}
