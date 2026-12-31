// The part of something long that shows: from one place to another. Knows nothing of widgets.

import 'dart:math';

import 'package:flutter/foundation.dart';

class Span extends ChangeNotifier {
  Span(this.all, {double? to, this.least = 1}) : _to = min(all, to ?? all);

  /// How long all of it is, in whatever it is counted.
  final double all;

  /// So much shows at least.
  final double least;

  double _from = 0, _to;
  double get from => _from;
  double get to => _to;
  double get long => _to - _from;
  bool get isAll => long >= all;

  /// Shows from there to there, or what is nearest to it.
  void show(double from, double to) {
    final long = (to - from).clamp(min(least, all), all).toDouble(), first = from.clamp(0, all - long).toDouble();
    if (first == _from && first + long == _to) return;
    _from = first;
    _to = first + long;
    notifyListeners();
  }

  void showAll() => show(0, all);

  /// Goes on by so much.
  void move(double by) => show(_from + by, _from + by + long);

  /// Closer if `by` is above 1. What is at `at`, from 0 on the left to 1 on the right, stays there.
  void zoom(double by, [double at = 0.5]) {
    final long = (this.long / by).clamp(min(least, all), all).toDouble(), fixed = _from + this.long * at;
    show(fixed - long * at, fixed - long * at + long);
  }

  /// Brings a place into sight, in the middle if it was not there.
  void bring(double place) {
    if (place < _from || place > _to) show(place - long / 2, place + long / 2);
  }

  /// Where a place is on a line that is so wide, and the other way round.
  double xOf(double place, double wide) => long == 0 ? 0 : (place - _from) / long * wide;
  double placeOf(double x, double wide) => wide == 0 ? _from : _from + x / wide * long;
}

/// Round steps for the lines of a ruler: 1, 2 or 5 and so many zeros, so that at most `most` fit.
double stepFor(double long, int most) {
  if (long <= 0 || most < 1) return 1;
  final raw = long / most, power = pow(10, (log(raw) / ln10).floor()).toDouble();
  for (final step in const [1, 2, 5, 10]) {
    if (step * power >= raw * (1 - 1e-9)) return step * power;
  }
  return 10 * power;
}
