// What the core says about something that was measured one after the other. Knows nothing of
// widgets.

import 'dart:convert';
import 'dart:math';
import 'dart:typed_data';

import '../../core/door.dart';
import '../../parts/chart/numbers.dart' show write;
import '../../parts/chart/words.dart' show numberWords;

class Channel {
  const Channel({required this.at, required this.name, required this.unit, required this.rate, required this.many, required this.full, required this.isSound});

  /// Its place in the list of the core.
  final int at;
  final String name, unit;

  /// How many values it has in a second, if anybody knows.
  final double? rate;
  final int many;

  /// The lowest and highest value that the file can hold.
  final ({double low, double high})? full;
  final bool isSound;

  /// A value, for somebody to read. A sound has no unit, so it says how much of the loudest it is.
  String say(double value) => isSound ? '${write(value * 100, significant: 3)}%' : [numberWords(value), if (unit.isNotEmpty) unit].join(' ');
  String sayBoth(double low, double high) => isSound ? '${say(low)} to ${say(high)}' : '${numberWords(low)} to ${say(high)}';
}

typedef Mark = ({int kind, double at, double long});

/// What a file is, before any of its values are there.
class StripAbout {
  StripAbout(Json said, {required bool isSound})
    : long = _number(said['long']) ?? 0, hasTime = said['has_time'], begins = said['begins'], quick = _number(said['quick']) ?? 0,
      notes = (said['notes'] as List).cast(), leftOut = said['left_out'],
      gaps = [for (final one in said['gaps'] as List) (from: _number((one as List)[0]) ?? 0, to: _number(one[1]) ?? 0)],
      kinds = ((said['marks'] as Json)['kinds'] as List).cast(), hasMoreMarks = (said['marks'] as Json)['has_more'],
      channels = [
        for (final (at, one) in (said['channels'] as List).cast<Json>().indexed) Channel(
          at: at, name: one['name'], unit: one['unit'], rate: _number(one['rate']), many: one['many'], isSound: isSound,
          full: switch (one['full']) {
            [final num low, final num high] => (low: _as32(low.toDouble()), high: _as32(high.toDouble())),
            _ => null,
          },
        ),
      ],
      marks = _marks(said['marks']);

  /// In seconds, or in values if nobody knows the time.
  final double long, quick;
  final bool hasTime;

  /// When it was made, as `2026-12-19 04:22:00`.
  final String? begins;
  final List<String> notes;
  final int leftOut;
  final List<Channel> channels;
  final List<({double from, double to})> gaps;

  /// What the marks say, each once. The marks are in the order of time.
  final List<String> kinds;
  final List<Mark> marks;
  final bool hasMoreMarks;

  static List<Mark> _marks(Json said) {
    final kind = said['kind'] as List, at = said['at'] as List, long = said['long'] as List;
    return [for (var i = 0; i < at.length; i++) (kind: kind[i], at: _number(at[i]) ?? 0, long: _number(long[i]) ?? 0)];
  }
}

double? _number(Object? said) => (said as num?)?.toDouble();

/// As the values of a window come, so that the highest one is not a little above itself.
double _as32(double value) => (Float32List(1)..[0] = value)[0];

Float32List _unpacked(Object? packed) {
  final bytes = base64Decode(packed! as String);
  return bytes.buffer.asFloat32List(bytes.offsetInBytes, bytes.length ~/ 4);
}

/// Values that follow each other, the moment of the first one, and how far it is to the next.
typedef Piece = ({double at, double every, Float32List values});

/// What one channel shows in a window: the lowest and highest value of each place, or the values.
class Drawn {
  Drawn(Json said)
    : each = _number(said['each']) ?? 0, low = said['low'] == null ? null : _unpacked(said['low']), high = said['high'] == null ? null : _unpacked(said['high']),
      pieces = [for (final one in (said['runs'] as List? ?? const []).cast<Json>()) (at: _number(one['at'])!, every: _number(one['every'])!, values: _unpacked(one['values']))];

  /// Places that were worked out from others.
  Drawn.of(Float32List this.low, Float32List this.high) : each = 0, pieces = const [];

  /// So many values are in a place.
  final double each;
  final Float32List? low, high;
  final List<Piece> pieces;

  /// The lowest and highest of all, without what is no number.
  late final ({double low, double high})? ends = _ends();

  ({double low, double high})? _ends() {
    var least = double.infinity, most = double.negativeInfinity;
    for (final some in [?low, ?high, for (final piece in pieces) piece.values]) {
      for (final one in some) {
        if (!one.isFinite) continue;
        if (one < least) least = one;
        if (one > most) most = one;
      }
    }
    return least > most ? null : (low: least, high: most);
  }
}

/// A part of the strip, cut into places.
class StripWindow {
  StripWindow(Json said)
    : from = _number(said['from'])!, to = _number(said['to'])!, places = said['places'],
      channels = {for (final one in (said['channels'] as List).cast<Json>()) one['channel'] as int: Drawn(one)};
  final double from, to;
  final int places;
  final Map<int, Drawn> channels;

  double get wide => (to - from) / places;
}

/// How strong each pitch of a channel is in a window.
class Strengths {
  Strengths(Json said)
    : from = _number(said['from'])!, to = _number(said['to'])!, places = said['places'], rows = said['rows'], lowest = _number(said['lowest'])!, highest = _number(said['highest'])!,
      strong = base64Decode(said['strong']), isExact = said['is_exact'], parts = said['parts'], allParts = said['all_parts'] {
    // A picture is made of it, which needs exactly as many dots as its sides say.
    if (places < 1 || rows < 1 || strong.length != places * rows) throw const FormatException('The pitches do not fit their picture.');
  }
  final double from, to, lowest, highest;
  final int places, rows;

  /// The highest pitch first. Each step is half a decibel, and 0 is nothing at all.
  final Uint8List strong;

  /// Whether all of the window was used, or else so many parts of each place.
  final bool isExact;
  final int parts, allParts;

  /// Where a pitch stands, from 0 at the top to 1. An octave has the same height everywhere.
  double shareOf(double pitch) => log(highest / pitch) / log(highest / lowest);
}
