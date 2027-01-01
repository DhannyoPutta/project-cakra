// How a moment of a recording is written, and where the lines of its ruler stand. Knows nothing of
// widgets.

import 'dart:math';

import '../../parts/chart/words.dart' show numberWords;
import '../span.dart' show stepFor;

/// Counted from its start: `0:14:20.35`. Below an hour, `hasHours` can leave out the first number.
String clockWords(double seconds, {int digits = 0, bool hasHours = true}) {
  final parts = pow(10, digits).toInt(), all = (seconds.abs() * parts).round(), whole = all ~/ parts, hours = whole ~/ 3600;
  String two(int number) => '$number'.padLeft(2, '0');
  final minutes = whole ~/ 60 % 60, rest = digits == 0 ? '' : '.${'${all % parts}'.padLeft(digits, '0')}';
  return '${seconds < 0 && all > 0 ? '-' : ''}${hasHours || hours > 0 ? '$hours:${two(minutes)}' : minutes}:${two(whole % 60)}$rest';
}

/// How long something is: `0.9 s`, `2 min 5 s` or `1 h`. Nobody needs the seconds beside hours.
String longWords(double seconds) => switch (seconds) {
  < 1e-3 => '${numberWords(seconds * 1e6)} µs',
  < 1 => '${numberWords(seconds * 1e3)} ms',
  < 60 => '${numberWords(seconds)} s',
  _ => _parts(seconds.round()),
};

String _parts(int seconds) {
  final hours = seconds ~/ 3600, minutes = seconds ~/ 60 % 60, rest = seconds % 60;
  return [if (hours > 0) '$hours h', if (minutes > 0) '$minutes min', if (hours == 0 && rest > 0) '$rest s'].join(' ');
}

const _day = 86400.0;
const _steps = [1.0, 2.0, 5.0, 10.0, 15.0, 30.0, 60.0, 120.0, 300.0, 600.0, 900.0, 1800.0, 3600.0, 7200.0, 10800.0, 21600.0, 43200.0, _day];

/// Round steps of time for the lines of a ruler, so that at most `most` fit into this long.
double timeStep(double long, int most) {
  final raw = long / max(1, most);
  if (raw < 0.5) return stepFor(long, most);
  if (raw > _day) return stepFor(long / _day, most).ceilToDouble() * _day;
  return _steps.firstWhere((step) => step >= raw * (1 - 1e-9), orElse: () => _day);
}

/// So many digits behind the seconds tell apart what is this far from each other.
int digitsFor(double step) => step >= 1 || step <= 0 ? 0 : (-log(step) / ln10 - 1e-9).ceil().clamp(1, 7);
