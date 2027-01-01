// Sounds and measurements that are made up, and a core that answers questions about them in the
// slowest and plainest way.

import 'dart:convert';
import 'dart:math';
import 'dart:typed_data';

import 'package:cakrawala_app/core/door.dart';

class Signal1 {
  const Signal1(this.name, this.values, {this.unit = '', this.full});
  final String name, unit;
  final Float32List values;
  final (double, double)? full;
}

/// All channels have the same rate. Without one, a place is the number of a value.
class Signals {
  Signals(this.channels, {this.rate, this.marks = const [], this.gaps = const [], this.notes = const [], this.kind = 'edf', this.quick, this.begins, this.lasts});
  final List<Signal1> channels;
  final double? rate;
  final List<(String, double, double)> marks;

  /// In them, nothing was measured.
  final List<(double, double)> gaps;
  final List<String> notes;
  final String kind;

  /// Whoever wants to see more of it has to say yes first.
  final double? quick;
  final String? begins;

  /// How long it is if it has no channels.
  final double? lasts;
  final asked = <Json>[];

  double get _every => rate == null ? 1 : 1 / rate!;
  int get many => channels.firstOrNull?.values.length ?? 0;
  double get long => lasts ?? many * _every;

  Json get about {
    final kinds = {for (final mark in marks) mark.$1}.toList();
    return {
      'kind': kind, 'words': 'made up', 'shape': 'strip', 'why': 'it begins like one', 'bytes': many * 2 * channels.length, 'can': [{'kind': kind, 'words': 'made up'}, {'kind': 'bytes', 'words': 'bytes'}],
      'about': {
        'long': long, 'has_time': rate != null, 'begins': begins, 'notes': notes, 'left_out': 0, 'quick': quick ?? long,
        'channels': [for (final one in channels) {'name': one.name, 'unit': one.unit, 'rate': rate, 'many': many, 'full': one.full == null ? null : [one.full!.$1, one.full!.$2]}],
        'gaps': [for (final (from, to) in gaps) [from, to]],
        'marks': {'kinds': kinds, 'kind': [for (final mark in marks) kinds.indexOf(mark.$1)], 'at': [for (final mark in marks) mark.$2], 'long': [for (final mark in marks) mark.$3], 'has_more': false},
      },
    };
  }

  bool _isGap(double at) => gaps.any((gap) => at >= gap.$1 && at < gap.$2);
  static String _packed(Float32List all) => base64Encode(all.buffer.asUint8List(all.offsetInBytes, all.lengthInBytes));

  Json answer(Json body) {
    final ask = body['ask'] as Json, knows = body['knows'] == true;
    asked.add(ask);
    double number(String name) => (ask[name] as num).toDouble();
    final isLong = quick != null && !knows && ask['is'] != 'at' && number('to') - number('from') > quick!;
    if (isLong) return {'asks': {'words': 'medium', 'grade': 'medium', 'work': '3.2 GB'}};
    return switch (ask['is']) {
      'window' => _window((ask['channels'] as List).cast(), number('from'), number('to'), ask['places']),
      'at' => {'at': ask['at'], 'channels': [for (final int one in ask['channels'] as List) _at(one, number('at'))]},
      'stretch' => {'from': ask['from'], 'to': ask['to'], 'channels': [for (final int one in ask['channels'] as List) _stretch(one, number('from'), number('to'))]},
      _ => _pitches(ask['channel'], number('from'), number('to'), ask['places'], ask['rows']),
    };
  }

  int _numberAt(double at) => (at / _every - 1e-3).ceil().clamp(0, many);

  Json _window(List<int> wanted, double from, double to, int places) {
    final each = (to - from) / places / _every;
    return {
      'from': from, 'to': to, 'places': places,
      'channels': [
        for (final one in wanted) if (each > 1) () {
          final values = channels[one].values, low = Float32List(places)..fillRange(0, places, double.nan), high = Float32List(places)..fillRange(0, places, double.nan);
          for (var place = 0; place < places; place++) {
            final start = _numberAt(from + (to - from) * place / places), end = _numberAt(from + (to - from) * (place + 1) / places);
            if (start >= end || _isGap(start * _every)) continue;
            var least = double.infinity, most = double.negativeInfinity;
            for (var i = start; i < end; i++) {
              least = min(least, values[i]);
              most = max(most, values[i]);
            }
            low[place] = least;
            high[place] = most;
          }
          return {'channel': one, 'each': each, 'low': _packed(low), 'high': _packed(high)};
        }() else () {
          final start = max(0, _numberAt(from) - 1), end = min(many, _numberAt(to) + 1), runs = <Json>[];
          for (var i = start; i < end; i++) {
            if (_isGap(i * _every)) continue;
            final begin = i;
            while (i < end && !_isGap(i * _every)) {
              i++;
            }
            runs.add({'at': begin * _every, 'every': _every, 'values': _packed(Float32List.fromList(channels[one].values.sublist(begin, i)))});
          }
          return {'channel': one, 'each': each, 'runs': runs};
        }(),
      ],
    };
  }

  Json _at(int one, double at) {
    final i = (at / _every).round().clamp(0, many - 1);
    return _isGap(at) ? {'channel': one, 'at': null, 'value': null} : {'channel': one, 'at': i * _every, 'value': channels[one].values[i]};
  }

  Json _stretch(int one, double from, double to) {
    final values = channels[one].values, start = _numberAt(from), end = _numberAt(to);
    var low = start, high = start, sum = 0.0, squares = 0.0;
    for (var i = start; i < end; i++) {
      if (values[i] < values[low]) low = i;
      if (values[i] > values[high]) high = i;
      sum += values[i];
      squares += values[i] * values[i];
    }
    final count = max(1, end - start), mean = sum / count;
    return {
      'channel': one, 'many': end - start, 'none': 0, 'low': values[low], 'low_at': low * _every, 'high': values[high], 'high_at': high * _every, 'mean': mean,
      'spread': sqrt(max(0, squares / count - mean * mean)), 'loud': sqrt(squares / count),
    };
  }

  Json _pitches(int one, double from, double to, int places, int rows) {
    const size = 512;
    final values = channels[one].values, strong = Uint8List(places * rows), re = Float64List(size), im = Float64List(size);
    for (var place = 0; place < places; place++) {
      final middle = _numberAt(from + (to - from) * (place + 0.5) / places);
      for (var i = 0; i < size; i++) {
        final at = middle - size ~/ 2 + i, turned = _turned(i, size);
        re[turned] = at < 0 || at >= many ? 0 : values[at] * (0.5 - 0.5 * cos(2 * pi * i / size));
        im[turned] = 0;
      }
      _transform(re, im);
      for (var row = 0; row < rows; row++) {
        double edge(int row) => pow(size / 2, 1 - row / rows).toDouble();
        final first = edge(row + 1).ceil(), last = edge(row).floor();
        var most = 0.0;
        double strength(int i) => re[i] * re[i] + im[i] * im[i];
        for (var i = first; i <= last; i++) {
          most = max(most, strength(i));
        }
        if (first > last) {
          final middle = sqrt(edge(row + 1) * edge(row)), below = middle.floor();
          most = strength(below) * (below + 1 - middle) + strength(below + 1) * (middle - below);
        }
        strong[row * places + place] = (255 + 20 * log(max(1e-30, most * 16 / size / size)) / ln10).clamp(1, 255).toInt();
      }
    }
    return {
      'from': from, 'to': to, 'places': places, 'rows': rows, 'lowest': rate! / size, 'highest': rate! / 2, 'strong': base64Encode(strong),
      'is_exact': (to - from) / places * rate! <= size / 2, 'parts': 1, 'all_parts': ((to - from) / places * rate! / (size / 2)).ceil(),
    };
  }

  static int _turned(int value, int size) {
    var out = 0;
    for (var bit = 1; bit < size; bit *= 2) {
      out = out * 2 + (value & bit == 0 ? 0 : 1);
    }
    return out;
  }

  static void _transform(Float64List re, Float64List im) {
    for (var long = 2; long <= re.length; long *= 2) {
      for (var start = 0; start < re.length; start += long) {
        for (var i = 0; i < long ~/ 2; i++) {
          final turn = -2 * pi * i / long, a = start + i, b = a + long ~/ 2, x = re[b] * cos(turn) - im[b] * sin(turn), y = re[b] * sin(turn) + im[b] * cos(turn);
          re[b] = re[a] - x;
          im[b] = im[a] - y;
          re[a] += x;
          im[a] += y;
        }
      }
    }
  }
}

/// A quiet night with coughs, a telephone and a door. One of the coughs is too loud for the microphone.
Signals night({double minutes = 10, double rate = 4000, double? quick, List<String> notes = const []}) {
  final chance = Random(4), many = (minutes * 60 * rate).round(), values = Float32List(many), marks = <(String, double, double)>[];
  for (var i = 0; i < many; i++) {
    values[i] = (chance.nextDouble() - 0.5) * 0.03 * (1.4 + sin(i / rate / 40));
  }
  for (var at = 11.0; at < minutes * 60 - 5; at += 9 + chance.nextDouble() * 32) {
    final kind = chance.nextDouble(), loud = 0.25 + chance.nextDouble() * 0.6;
    final (name, long) = kind < 0.6 ? ('cough', 0.7) : kind < 0.85 ? ('phone', 1.6) : ('door', 2.4);
    marks.add((name, at, long));
    final first = (at * rate).round();
    for (var i = 0; i < long * rate; i++) {
      final t = i / rate, own = switch (name) {
        'cough' => (chance.nextDouble() * 2 - 1) * exp(-t * 6) * loud * (0.4 + 0.6 * sin(t * 900 * 2 * pi).abs()),
        'phone' => (sin(t * 620 * 2 * pi) + 0.4 * sin(t * 1240 * 2 * pi)) * 0.6 * loud * (t % 0.4 < 0.25 ? 1 : 0.05),
        _ => (sin(t * 90 * 2 * pi) + 0.5 * sin(t * 180 * 2 * pi)) * exp(-t * 2.4) * loud,
      };
      values[first + i] += marks.length == 6 ? own * 5 : own;
    }
  }
  for (var i = 0; i < many; i++) {
    values[i] = values[i].clamp(-1, 1);
  }
  return Signals([Signal1('sound', values, full: (-1, 1))], rate: rate, marks: marks, kind: 'wav', quick: quick, notes: notes);
}

const _leads = {'I': 0.9, 'II': 0.75, 'III': 0.45, 'aVR': -0.75, 'aVL': 0.4, 'aVF': 0.6, 'V1': -0.5, 'V2': 0.55, 'V3': 0.8, 'V4': 1.1, 'V5': 0.95, 'V6': 0.7};

/// Twelve channels of a heart, with a gap in the middle.
Signals heart({double seconds = 60, double rate = 250, bool hasGap = true}) {
  final chance = Random(2), many = (seconds * rate).round();
  double beat(double t) {
    double bump(double at, double wide, double high) => high * exp(-pow((t - at) / wide, 2));
    return bump(0.18, 0.03, 0.12) + bump(0.28, 0.009, 1.0) - bump(0.31, 0.012, 0.22) + bump(0.5, 0.05, 0.24);
  }

  return Signals([
    for (final MapEntry(:key, :value) in _leads.entries) Signal1(
      key, Float32List.fromList([for (var i = 0; i < many; i++) beat(i / rate % 0.83) * value + (chance.nextDouble() - 0.5) * 0.02]), unit: 'mV', full: (-3.2768, 3.2767)),
  ], rate: rate, begins: '2026-12-19 23:15:00', gaps: hasGap ? [(seconds * 0.55, seconds * 0.7)] : const [], marks: [('extra beat', seconds * 0.2, 0.8), ('patient moved', seconds * 0.4, 3), ('extra beat', seconds * 0.8, 0.8)]);
}
