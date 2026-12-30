// The two scales of a chart: where a number or a day stands on it, and what is written beside it.

import 'dart:math' as math;

import 'figure.dart';
import 'format.dart';
import 'numbers.dart';
import 'paper.dart';
import 'paths.dart';
import 'plot.dart';
import 'words.dart';

const widestBar = 24.0;

/// A name is not cut to fewer letters than this.
const _shortest = 6;

/// Every so many numbers stand below a chart if there is no room for all, and at most so many.
const _every = [2, 3, 5, 6, 10, 12, 20, 25, 50, 100];
const _mostWords = 8;

/// What a place from left to right is called. Without the year if `isFull` is not so and all have the
/// same one.
typedef PlaceOf = String Function(double at, bool isFull);

typedef Up = ({List<double> ticks, List<String> words, double from, double to});

/// The numbers beside a chart. Somebody can want other ends, and then the scale ends exactly there.
/// Shares are percentages too, and always go from 0 to 100.
Up upOf(Scaled axis, Iterable<double> values, {bool isShare = false, bool hasBars = false, bool? isPercent}) {
  final (from: ownFrom, to: ownTo) = isShare ? (from: null, to: null) : _endsOf(axis);
  final all = [for (final value in [...values, ...?axis.ticks]) if (!axis.isLog || value > 0) value];
  final lowest = isShare ? 0.0 : ownFrom ?? (all.isEmpty ? 1.0 : least(all));
  final low = ownTo != null && lowest >= ownTo ? ownTo - (ownTo == 0 ? 1 : ownTo.abs()) : lowest;
  final high = math.max(low, isShare ? 100.0 : ownTo ?? (all.isEmpty ? 1.0 : most(all)));
  final round = axis.isLog ? _tensOf(low, high, hasBars && ownFrom == null) : ticksOf(low, high);
  final from = ownFrom ?? round.first, to = ownTo ?? round.last;
  final wanted = axis.ticks ?? ((ownFrom == null && ownTo == null) || axis.isLog ? round : ticksFrom(from, to));
  final ticks = [for (final tick in wanted) if (tick >= from && tick <= to) tick];
  final format = axis.format;
  final words = format != null ? ticks.map((isPercent ?? isShare ? percentFormat : numberFormat)(format)) : axis.isLog ? ticks.map(numberWords) : tickWords(ticks);
  return (ticks: ticks, words: [for (final word in words) isShare && format == null ? '$word%' : word], from: from, to: to);
}

/// Where somebody wants a scale to end. One of tens never comes to 0, so it cannot end there.
({double? from, double? to}) _endsOf(Scaled axis) {
  if (axis.isWords) return (from: null, to: null);
  double? end(double? at) => axis.isLog && at != null && at <= 0 ? null : at;
  return (from: end(axis.from), to: end(axis.to));
}

/// Each ten times as large as the one before, or with a few between them if there is only one step.
/// `isBelow` leaves room below the smallest one, so that its bar can be seen.
List<double> _tensOf(double low, double high, bool isBelow) {
  final near = log10(math.max(low, double.minPositive));
  final from = isBelow ? (near - 1e-9).ceil() - 1 : (near + 1e-9).floor();
  final to = math.max(from + 1, (log10(math.max(high, double.minPositive)) - 1e-9).ceil());
  if (to - from == 1) return [for (final times in const [1, 2, 5, 10]) tidy(times * powerOf(from))];
  final every = ((to - from) / 5).ceil();
  // It has to go as far as the largest one.
  return [for (var at = from; at <= to; at += every) powerOf(at), if ((to - from) % every != 0) powerOf(to)];
}

/// Where a value stands. On a scale of tens, what is not above zero stands at its beginning.
Scale placed(bool isLog, double low, double high, double from, double to) {
  if (!isLog || low <= 0) return scaleOf(low, high, from, to);
  final own = scaleOf(log10(low), log10(high), from, to);
  return (value) => own(log10(value > 0 ? value : low));
}

typedef Across = ({double slot, double from, double to, Scale xOf});

Across acrossOf(Scaled axis, List<double> ats, double right, {List<List<double>> bars = const [], int columns = 1, List<({double from, double to})> bins = const [], double room = 3}) {
  if (axis.isWords) {
    final many = axis.words.length, slot = right / math.max(1, many);
    return (slot: slot, from: 0, to: many - 1, xOf: (at) => (at + 0.5) * slot);
  }
  final isLog = axis.isNumber && axis.isLog;
  final every = [...ats, for (final (:from, :to) in bins) ...[from, to]];
  final above = isLog ? [for (final at in every) if (at > 0) at] : every;
  final all = above.isEmpty ? every : above, own = _endsOf(axis);
  // A bar that begins at 0 or below has no beginning on a scale of tens, so it gets one step of it.
  final isOpen = isLog && bins.any((bin) => bin.from <= 0 && bin.to > 0);
  final from = own.from ?? least(all) / (isOpen ? 10 : 1), to = math.max(from, own.to ?? most(all));
  if (bins.isNotEmpty) return (slot: right, from: from, to: to, xOf: placed(isLog, from, to, 0, right));
  if (from == to) return (slot: right, from: from, to: to, xOf: (_) => right / 2);
  // Only between bars and boxes, because a line next to them can have many more places.
  final places = {for (final own in bars) for (final at in own) at / 2}.toList()..sort();
  var gap = to / 2 - from / 2;
  for (var i = 1; i < places.length; i++) {
    gap = math.min(gap, places[i] - places[i - 1]);
  }
  // Room for half of the bars on each side, and for the end of a line.
  final share = gap / (to / 2 - from / 2);
  final side = bars.isNotEmpty ? math.min(right * share / (1 + share) / 2, widestBar * columns / 2) : room;
  return (slot: (right - 2 * side) * share, from: from, to: to, xOf: placed(isLog, from, to, side, right - side));
}

PlaceOf wordsAt(Scaled axis, List<double> ats, {bool isPercent = false}) {
  final format = axis.format;
  if (axis.isWords) {
    final words = axis.words;
    return (at, _) {
      // A point can stand a little beside its word.
      final i = rounded(at);
      return i >= 0 && i < words.length ? words[i] : '';
    };
  }
  if (axis.isNumber) {
    final written = format == null ? placeWords : (isPercent ? percentFormat : numberFormat)(format);
    return (at, _) => written(at);
  }
  final hasYears = ats.isNotEmpty && yearOf(ats.first) != yearOf(ats.last), isDay = axis.isDay;
  // All of them would look the same.
  final isFine = ats.isNotEmpty && most(ats) - least(ats) < 60000;
  final own = format == null ? null : timeFormat(format);
  // The box beside the pointer always says the whole day.
  return (at, isFull) => own != null && !isFull ? own(at) : timeWords(at, isDay, hasYear: isFull || hasYears, isFine: isFine);
}

final _digits = RegExp(r'^\d+$');

/// Round numbers, each of a few words, or only the first and the last. `slot` is the room of each, and
/// `y` is how low they stand.
List<Label> belowOf(Scaled axis, List<double> ats, Paper paper, {required double from, required double to, required double slot, required double right, required double y, required Scale middleOf, required PlaceOf placeOf}) {
  double half(String words) => paper.wideOf(words) / 2;
  Label inside(double x, String words) {
    if (x - half(words) < 0) return Label(0, y, words, 'start');
    return x + half(words) > right ? Label(right, y, words, 'end') : Label(x, y, words, 'middle');
  }

  if (axis.ticks case final ticks?) {
    // Those that would cover the one before are left out.
    var end = double.negativeInfinity;
    final labels = <Label>[];
    for (final tick in [for (final tick in ticks) if (tick >= from && tick <= to) tick]..sort()) {
      final words = placeOf(tick, false), x = math.max(half(words), math.min(right - half(words), middleOf(tick)));
      if (x - half(words) < end + 4) continue;
      end = x + half(words);
      labels.add(inside(middleOf(tick), words));
    }
    return labels;
  }
  if (axis.isNumber) {
    // Small ones are written together, like those that go up, unless they have a format or a sign.
    List<String> wordsOf(List<double> ticks) {
      final words = [for (final tick in ticks) placeOf(tick, false)];
      final isPlain = !axis.isLog && ticks.indexed.every((one) => one.$2.abs() < 1 && words[one.$1] == placeWords(one.$2));
      return isPlain ? tickWords(ticks) : words;
    }

    // The ends themselves can have many more digits than what is written.
    final finest = axis.isLog ? [from, to] : ticksIn(from, to, 6, isWhole: axis.isWhole);
    final longest = paper.widestOf([...wordsOf(finest), '000']) + 16;
    final ticks = axis.isLog ? upOf(axis, [from, to]).ticks : ticksIn(from, to, math.min(axis.isWhole ? 10 : 6, (right / longest).floor()), isWhole: axis.isWhole);
    // A whole number stands below the middle of its own bar, and the last edge has none.
    final own = [for (final tick in ticks) if (middleOf(tick) <= right && (!axis.isLog || tick >= from)) tick], words = wordsOf(own);
    if (own.length > 1) return [for (final (i, tick) in own.indexed) inside(middleOf(tick), words[i])];
  }
  if (axis.isWords) {
    // Cut words are enough to tell the groups apart, and the box beside the pointer has all of them.
    final names = axis.words, room = slot - 4;
    final all = [for (final word in names) room < _shortest * paper.wideOf('n') ? word : paper.cutTo(word, room)];
    if (all.every((word) => paper.wideOf(word) <= room) && all.toSet().length == names.toSet().length) {
      return [for (final (i, words) in all.indexed) Label(middleOf(i.toDouble()), y, words, 'middle')];
    }
    // Between two numbers everybody can guess the others, such as hours. Between two names nobody can.
    if (names.every(_digits.hasMatch)) {
      final longest = paper.widestOf(names);
      // At the edges they move inwards, towards the next one.
      final wide = longest + 8 + math.max(0, (longest - slot) / 2);
      final every = _every.where((step) => step * slot >= wide && names.length / step <= _mostWords).firstOrNull;
      if (every != null) return [for (var i = 0; i < names.length; i += every) inside(middleOf(i.toDouble()), names[i])];
    }
  }
  final first = axis.isWords ? 0.0 : ats.firstOrNull ?? from, last = axis.isWords ? to : ats.lastOrNull ?? to;
  if (first == last) return [inside(middleOf(first), placeOf(first, false))];
  final fits = right / 2 - 6;
  return [Label(0, y, paper.cutTo(placeOf(first, false), fits), 'start'), Label(right, y, paper.cutTo(placeOf(last, false), fits), 'end')];
}
