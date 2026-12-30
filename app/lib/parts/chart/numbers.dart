// Numbers as a browser writes and rounds them. A chart has to say the same in every launcher, and
// Dart does some of this differently or not at all.

import 'dart:math' as math;

import 'package:flutter/foundation.dart' show mergeSort;

/// Without `.0` behind a whole one.
String plain(double value) {
  final words = '$value';
  return words == '-0.0' ? '0' : words.endsWith('.0') ? words.substring(0, words.length - 2) : words;
}

/// With at most one digit behind the point, for places on the screen.
double short(double pixels) => double.parse(pixels.toStringAsFixed(1));
String spot(double x, double y) => '${plain(short(x))},${plain(short(y))}';

/// A half goes up, also below zero.
int rounded(double value) => (value + 0.5).floor();

/// The same for one that can be larger than a whole number of the computer.
double nearest(double value) => (value + 0.5).floorToDouble();

/// The largest whole number whose power of ten is not above it, apart from its very last digit.
int tenOf(double value) {
  final ten = int.parse(value.toStringAsExponential().split('e')[1]);
  return value >= powerOf(ten + 1) * (1 - 2e-16) ? ten + 1 : ten;
}

double powerOf(int ten) => double.parse('1e$ten');

double log10(double value) {
  final near = math.log(value) / math.ln10, whole = near.roundToDouble();
  return (near - whole).abs() < 1e-9 && value == powerOf(whole.toInt()) ? whole : near;
}

/// Without the last digits, where a sum of fractions is only nearly right.
double tidy(double value) => double.parse(value.toStringAsPrecision(14));

/// Without digits that say nothing where one step is this wide.
double roundOf(double value, double step) => double.parse(value.toStringAsFixed((1 - tenOf(step)).clamp(0, 15)));

double least(Iterable<double> all) => all.reduce(math.min);
double most(Iterable<double> all) => all.reduce(math.max);

/// Equals stay in their order, which `sort` does not promise.
List<T> inOrder<T>(Iterable<T> all, int Function(T one, T other) compare) {
  final own = [...all];
  mergeSort(own, compare: compare);
  return own;
}

Map<K, List<T>> grouped<K, T>(Iterable<T> all, K Function(T one) keyOf) {
  final groups = <K, List<T>>{};
  for (final one in all) {
    (groups[keyOf(one)] ??= []).add(one);
  }
  return groups;
}

/// A number written in English: with commas, and rounded where a half goes away from zero. The
/// digits are those that one reads, so 1.005 gets to 1.01. `isShort` writes 12K and 3.4M.
String write(double value, {int? digits, int least = 0, int? significant, bool isGrouped = true, bool isShort = false}) {
  if (value.isNaN) return 'NaN';
  final sign = value.isNegative ? '-' : '';
  if (value.isInfinite) return '$sign∞';
  final [head, ten] = value.abs().toStringAsExponential().split('e');
  final all = [for (final unit in head.replaceFirst('.', '').codeUnits) unit - 48];
  // Digits before the point.
  final before = value == 0 ? 1 : int.parse(ten) + 1;
  String done(int before, String behind) {
    final cut = significant ?? before + digits!;
    final (kept, more) = value == 0 ? (const [0], 0) : _cut(all, cut);
    return _placed(kept, before + more, least: significant == null ? least : 0, isGrouped: isGrouped, behind: behind);
  }

  if (!isShort || before <= 3) {
    final words = done(before, '');
    // 999.996 is 1K then.
    return '$sign${isShort && words == '1,000' ? '1K' : words}';
  }
  var step = math.min((before - 1) ~/ 3, 4);
  var words = done(before - 3 * step, '');
  if (words == '1,000' && step < 4) (words, step) = ('1', step + 1);
  // Four digits stay together there.
  if (step == 4 && words.length == 5) words = words.replaceFirst(',', '');
  return '$sign$words${const ['', 'K', 'M', 'B', 'T'][step]}';
}

/// The first `cut` digits, and 1 if that made one more of them.
(List<int>, int) _cut(List<int> all, int cut) {
  if (cut >= all.length) return (all, 0);
  if (cut < 0) return (const [0], 0);
  final kept = all.sublist(0, cut);
  if (all[cut] < 5) return (kept, 0);
  for (var i = cut - 1; i >= 0; i--) {
    if (kept[i] < 9) {
      kept[i]++;
      return (kept, 0);
    }
    kept[i] = 0;
  }
  return ([1, ...kept], 1);
}

String _placed(List<int> digits, int before, {required int least, required bool isGrouped, required String behind}) {
  int at(int i) => i >= 0 && i < digits.length ? digits[i] : 0;
  var whole = [for (var i = 0; i < before; i++) at(i)].join();
  if (whole.isEmpty) whole = '0';
  var part = [for (var i = before; i < digits.length; i++) at(i)].join().replaceFirst(RegExp(r'0+$'), '');
  part = part.padRight(least, '0');
  if (isGrouped) whole = whole.replaceAllMapped(RegExp(r'\B(?=(\d{3})+$)'), (_) => ',');
  return '$whole${part.isEmpty ? '' : '.$part'}$behind';
}
