// Days as texts such as 2026-03-31, for the calendar. It only calculates, and knows no time zone,
// because a day in a table has none.

final _day = RegExp(r'^\d{4}-\d\d-\d\d');

/// The day at the beginning of a text. Nothing if there is none, or no such day.
String? dayIn(String text) {
  final day = _day.stringMatch(text.trim());
  return day != null && moved(day, 0) == day ? day : null;
}

/// No calendar has a day before the first one, and later ones have a year with five digits.
final _first = DateTime.utc(1), _last = DateTime.utc(9999, 12, 31);

String _pad(int number, int long) => '$number'.padLeft(long, '0');

String _said(DateTime at) => '${_pad(at.year, 4)}-${_pad(at.month, 2)}-${_pad(at.day, 2)}';

/// So many days later, but never beyond the first and the last one.
String moved(String day, int by) {
  final at = DateTime.utc(int.parse(day.substring(0, 4)), int.parse(day.substring(5, 7)), int.parse(day.substring(8, 10)) + by);
  return _said(at.isBefore(_first) ? _first : at.isAfter(_last) ? _last : at);
}

String monthOf(String day) => day.substring(0, 7);

String monthAfter(String month, int by) {
  final year = int.parse(month.substring(0, 4)), number = int.parse(month.substring(5));
  // Counted from the first month there is.
  final at = ((year - 1) * 12 + number - 1 + by).clamp(0, 9999 * 12 - 1);
  return '${_pad(at ~/ 12 + 1, 4)}-${_pad(at % 12 + 1, 2)}';
}

String _lastOf(String month) => _said(DateTime.utc(int.parse(month.substring(0, 4)), int.parse(month.substring(5)) + 1, 0));

/// The same day in another month, or its last one if it is shorter.
String inMonth(String day, String month) {
  final last = _lastOf(month), same = '$month-${day.substring(8)}';
  return same.compareTo(last) > 0 ? last : same;
}

/// Whole weeks from Monday on, with all days of the month. The very last one ends early.
List<String> weeksOf(String month) {
  final first = '$month-01', before = DateTime.parse('${first}T00:00:00Z').weekday - 1, days = int.parse(_lastOf(month).substring(8));
  return {for (var i = 0; i < ((before + days) / 7).ceil() * 7; i++) moved(first, i - before)}.toList();
}

/// A first and a last day. Each can be missing.
typedef Span = ({String? from, String? to});

/// After a click on a day. It changes one end, and the next click the other one: `began` is the
/// first day if the last click chose it. A last day before the first one goes.
Span clicked(Span span, String day, String? began) {
  final (:from, :to) = span;
  if (from != null && day.compareTo(from) >= 0 && (to == null || began == from)) return (from: from, to: day);
  return (from: day, to: to != null && to.compareTo(day) < 0 ? null : to);
}

const _months = ['January', 'February', 'March', 'April', 'May', 'June', 'July', 'August', 'September', 'October', 'November', 'December'];

String monthWords(String month) => '${_months[int.parse(month.substring(5)) - 1]} ${month.substring(0, 4)}';

String dayWords(String day) => '${int.parse(day.substring(8))} ${monthWords(monthOf(day))}';
