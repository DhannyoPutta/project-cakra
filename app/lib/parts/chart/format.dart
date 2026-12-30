// How somebody wants numbers and days to be written, such as `$0,0.00` or `%d %b`. The engine
// checks the same words (`crates/engine/src/parts/look.rs`) before one comes here.

import 'numbers.dart';
import 'words.dart';

final _number = RegExp(r'^([^0]*)(0,0|0)(?:\.(0+))?(.*)$', dotAll: true);

/// One number written as `0`, `0.00` or `0,0`, with words around it. `%` counts in hundredths.
Written numberFormat(String format) {
  final found = _number.firstMatch(format);
  if (found == null) return numberWords;
  final before = found[1]!, behind = found[4]!, digits = (found[3] ?? '').length;
  final times = '$before$behind'.contains('%') ? 100 : 1;
  return (value) {
    final words = write(value.abs() * times, isGrouped: found[2] == '0,0', least: digits, digits: digits);
    // Nothing is below zero if it is written as zero.
    return '${value < 0 && words.contains(RegExp('[1-9]')) ? '-' : ''}$before$words$behind';
  };
}

/// The same for numbers that are percentages already, so 50 with `0%` is `50%`.
Written percentFormat(String format) {
  final written = numberFormat(format);
  return format.contains('%') ? (percent) => written(percent / 100) : written;
}

const days = ['Sunday', 'Monday', 'Tuesday', 'Wednesday', 'Thursday', 'Friday', 'Saturday'];
final _sign = RegExp('%(-?)(.)');

/// As `strftime` of Python and DuckDB does it.
Written timeFormat(String format) => (time) {
  if (time.abs() > lastTime) return placeWords(time);
  final at = dateOf(time);
  String two(int number) => '$number'.padLeft(2, '0');
  return format.replaceAllMapped(_sign, (found) {
    final words = switch (found[2]) {
      'd' => two(at.day), 'e' => '${at.day}'.padLeft(2), 'm' => two(at.month),
      'j' => '${at.difference(DateTime.utc(at.year)).inDays + 1}'.padLeft(3, '0'),
      'b' => months[at.month - 1].substring(0, 3), 'B' => months[at.month - 1],
      'a' => days[at.weekday % 7].substring(0, 3), 'A' => days[at.weekday % 7],
      'y' => two(at.year.remainder(100)), 'Y' => '${at.year}',
      'H' => two(at.hour), 'I' => two(at.hour % 12 == 0 ? 12 : at.hour % 12), 'M' => two(at.minute), 'S' => two(at.second),
      'p' => at.hour < 12 ? 'AM' : 'PM', '%' => '%',
      _ => found[0]!,
    };
    return found[1] == '-' ? words.replaceFirst(RegExp('^[0 ]+(?=.)'), '') : words;
  });
};
