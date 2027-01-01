// Molecules, clouds and shapes that are made up, and the answers that the core gives about them.

import 'dart:convert';
import 'dart:math';
import 'dart:typed_data';

import 'package:cakrawala_app/closer/space/solid.dart' show countsIn;
import 'package:cakrawala_app/core/door.dart';

typedef At = (double x, double y, double z);

double awayFrom(At one, At other) => sqrt(pow(one.$1 - other.$1, 2) + pow(one.$2 - other.$2, 2) + pow(one.$3 - other.$3, 2));

/// Three numbers of each, which is how the core sends them.
String _floats(Iterable<double> all) => base64Encode(Float32List.fromList([...all]).buffer.asUint8List());
String _counts(Iterable<int> all) => base64Encode(Uint32List.fromList([...all]).buffer.asUint8List());
String _groups(Iterable<int> all) => base64Encode(Uint16List.fromList([...all]).buffer.asUint8List());

class Made {
  Made(this.kind, this.points, {
    required this.what, this.unit, this.title, this.faces = const [], this.bonds = const [], this.by = const {}, this.chains = const [], this.isGuessed = false, this.colours = const [],
    this.measures = const [], this.names = const [], this.models = 0, this.trouble = const {}, this.open, this.inside, this.asksFirst = false, this.folds,
  });
  final String kind, what;
  final String? unit, title, folds;
  final List<At> points;
  final List<(int, int, int)> faces, colours;
  final List<(int, int)> bonds;

  /// The names of the groups of each way, and the group of each point or face.
  final Map<String, (List<String>, List<int>)> by;
  final List<Json> chains;
  final bool isGuessed, asksFirst;
  final List<double> measures;
  final List<String> names;
  final int models;
  final Json trouble;
  final int? open;
  final double? inside;
  final asked = <Json>[];

  Json get about => {
    'kind': kind, 'words': 'points in space', 'shape': 'space', 'why': 'its lines begin as in such a file', 'bytes': 80 * points.length, 'can': <Object>[], 'about': <String, dynamic>{},
  };

  late final _axes = [[for (final one in points) one.$1], [for (final one in points) one.$2], [for (final one in points) one.$3]];
  late final low = [for (final axis in _axes) axis.reduce(min)], high = [for (final axis in _axes) axis.reduce(max)];

  Object? read(Json ask, bool knows) {
    asked.add(ask);
    if (asksFirst && !knows) return {'asks': {'words': 'medium', 'grade': 'medium', 'work': '3.1 GB'}};
    return switch (ask['is']) { 'sum' => _sum, 'part' => _part(ask), 'chains' => _paths(ask['model']), 'around' => _around(ask['at'], (ask['near'] as num).toDouble()), _ => _one(ask['at'], (ask['near'] as num).toDouble()) };
  }

  late final Json _sum = {
    'what': what, 'unit': unit, 'title': title, 'points': points.length, 'faces': faces.length, 'kept': points.length, 'origin': [0.0, 0.0, 0.0], 'low': low, 'high': high,
    'middle': [for (final share in [0.01, 0.99]) [for (final axis in _axes) ([...axis]..sort())[((axis.length - 1) * share).round()]]],
    'models': models, 'has_colours': colours.isNotEmpty, 'is_guessed': isGuessed, 'folds': folds, 'chains': chains,
    'by': [for (final MapEntry(:key, :value) in by.entries) {'name': key, 'groups': [for (final (i, name) in value.$1.indexed) {'name': name, 'many': value.$2.where((one) => one == i).length}]}],
    'heights': [for (final (i, axis) in _axes.indexed) _spread(axis, low[i], high[i])],
    'shape': faces.isEmpty ? null : {'area': 1234.5, 'open': open ?? 0, 'inside': inside},
    'trouble': {'lost': 0, 'first': null, 'promised': null, 'is_cut': false, 'has_no_faces': false, 'again': 0, 'behind': 0, ...trouble},
  };

  static List<num> _spread(List<double> all, double low, double high) {
    final bars = List.filled(120, 0);
    for (final one in all) {
      bars[high > low ? ((one - low) / (high - low) * 120).floor().clamp(0, 119) : 60]++;
    }
    return bars;
  }

  /// Each part has 5 atoms, and the second one is its middle. It points from the third to the fourth.
  Json _paths(int model) {
    final from = models == 0 ? 0 : model * (points.length ~/ models);
    return {'apart': 8.5, 'chains': [
      for (final one in chains) () {
        final first = [for (final id in countsIn(one['first'])) id + from];
        List<double> out(int id) => id + 2 >= points.length ? [0, 0, 1] : [points[id + 2].$1 - points[id + 1].$1, points[id + 2].$2 - points[id + 1].$2, points[id + 2].$3 - points[id + 1].$3];
        return {
          'name': one['name'], 'ids': _counts(first), 'places': _floats(first.expand((id) => [points[id].$1, points[id].$2, points[id].$3])), 'sides': _floats(first.expand(out)),
          'measures': one['measures'], 'by': [for (final (_, of) in by.values) _groups([for (final id in first) of[id]])],
        };
      }(),
    ]};
  }

  bool _isBeside(int id) => !by.containsKey('part') || const ['ligand', 'water'].contains(by['part']!.$1[by['part']!.$2[id]]);

  /// Whole parts of 5 atoms each.
  Json _around(int at, double near) {
    final each = models == 0 ? points.length : points.length ~/ models, from = at ~/ each * each;
    final parts = {for (var i = from; i < from + each; i++) if (awayFrom(points[i], points[at]) <= near) (i - from) ~/ 5};
    return _said([for (final part in parts) for (var i = from + 5 * part; i < min(from + each, from + 5 * part + 5); i++) i]..sort(), 1 << 30);
  }

  Json _part(Json ask) {
    final int most = ask['most'], model = ask['model'];
    final hide = ask['hide'] as Json?, hidden = (hide?['groups'] as List?)?.cast<int>() ?? const <int>[], own = hide == null ? null : by.values.elementAt(hide['by']).$2;
    final within = (ask['within'] as List?)?.map((one) => (one as List).cast<num>()).toList();
    bool isIn(At at) => within == null || [for (final (i, one) in [at.$1, at.$2, at.$3].indexed) one >= within[0][i] && one <= within[1][i]].every((one) => one);
    final each = models == 0 ? points.length : points.length ~/ models;
    final all = faces.isEmpty
      ? [for (var i = each * model; i < each * (model + 1); i++) if ((ask['beside'] != true || _isBeside(i)) && !hidden.contains(own?[i]) && isIn(points[i])) i]
      : [for (final (i, (a, b, c)) in faces.indexed) if (!hidden.contains(own?[i]) && (isIn(points[a]) || isIn(points[b]) || isIn(points[c]))) i];
    return _said(all, most);
  }

  Json _said(List<int> all, int most) {
    // The real one is cleverer about it.
    final step = max(1, (all.length / most).ceil()), some = [for (var i = 0; i < all.length; i += step) all[i]];
    final corners = [for (final face in faces.isEmpty ? const <int>[] : some) ...[faces[face].$1, faces[face].$2, faces[face].$3]];
    final ids = faces.isEmpty ? some : ({...corners}.toList()..sort()), places = {for (final (i, id) in ids.indexed) id: i};
    return {
      'ids': _counts(ids), 'points': _floats(ids.expand((one) => [points[one].$1, points[one].$2, points[one].$3])), 'measures': _floats([if (measures.isNotEmpty) for (final one in ids) measures[one]]),
      'colours': base64Encode([if (colours.isNotEmpty) for (final one in ids) ...[colours[one].$1, colours[one].$2, colours[one].$3]]),
      'faces': _counts(corners.map((one) => places[one]!)),
      'bonds': faces.isEmpty ? _counts([for (final (a, b) in bonds) if (places[a] != null && places[b] != null) ...[places[a]!, places[b]!]]) : null,
      'by': [for (final (_, of) in by.values) _groups([for (final one in some) of[one]])], 'shown': some.length, 'all': all.length,
    };
  }

  Json _one(int at, double near) {
    final each = models == 0 ? points.length : points.length ~/ models, from = at ~/ each * each;
    final all = [for (var i = from; i < from + each; i++) if (i != at && awayFrom(points[i], points[at]) <= near) (i, awayFrom(points[i], points[at]))]..sort((one, other) => one.$2.compareTo(other.$2));
    List<double> place(int at) => [points[at].$1, points[at].$2, points[at].$3];
    return {
      'at': at, 'words': names.isEmpty ? null : names[at], 'place': place(at), 'colour': colours.isEmpty ? null : [colours[at].$1, colours[at].$2, colours[at].$3],
      'facts': [if (names.isNotEmpty) ['element', names[at][0]], if (measures.isNotEmpty) [isGuessed ? 'how sure' : 'moves', '${measures[at]}']],
      'near': [for (final (i, away) in all.take(12)) {'at': i, 'away': away, 'words': names.isEmpty ? null : names[i], 'place': place(i)}], 'near_all': all.length,
    };
  }
}

Json chainOf(String name, List<int> first) => {
  'name': name, 'letters': 'G' * first.length, 'numbers': base64Encode(Int32List.fromList([for (var i = 1; i <= first.length; i++) i]).buffer.asUint8List()),
  'measures': _floats(List.filled(first.length, 50)), 'first': _counts(first),
};

/// A protein of helices and sheets around a ligand, as a program guesses it: 5 atoms for each part.
Made protein({bool isGuessed = true, int models = 0, String folds = 'file'}) {
  final points = <At>[], names = <String>[], parts = <int>[], chains = <int>[], elements = <int>[], measures = <double>[], bonds = <(int, int)>[], all = <Json>[];
  final dice = Random(7);
  for (final (chain, name) in ['A', 'B'].indexed) {
    final numbers = <int>[], own = <double>[], first = <int>[], letters = StringBuffer();
    var number = 0;
    void part(At at, At out, int kind) {
      number++;
      final sure = (kind == 2 ? 62 : 92) + 16 * sin(number / 9) * (kind == 2 ? 1 : 0.5) + dice.nextDouble() * 4 - (number > 104 && number < 112 ? 25 : 0), from = points.length;
      final residue = ['HIS', 'GLY', 'SER', 'LEU', 'VAL'][number % 5];
      letters.write('HGSLV'[number % 5]);
      final (x, y, z) = at;
      final (u, v, w) = out;
      for (final (i, (atom, element, by, along)) in const [('N', 1, 0.3, -1.3), ('CA', 0, 1.0, 0.0), ('C', 0, 0.3, 1.2), ('O', 2, -0.3, 2.1), ('CB', 0, 2.3, 0.5)].indexed) {
        points.add((x + u * by + along * 0.35, y + v * by + along * 0.3, z + w * by + along * 0.9));
        names.add('$atom of $residue $number in $name');
        elements.add(element);
        parts.add(kind);
        chains.add(chain);
        measures.add(sure.clamp(5, 99).toDouble());
        bonds.add(switch (i) { 0 => number == 1 ? (from, from + 1) : (from - 3, from), 4 => (from + 1, from + 4), _ => (from + i - 1, from + i) });
      }
      numbers.add(number);
      own.add(measures.last);
      first.add(from + 1);
    }

    final aside = chain == 0 ? -19.0 : 19.0;
    for (var turn = 0; turn < 6; turn++) {
      final around = turn * pi / 3, cx = aside + cos(around) * 13, cy = sin(around) * 13, isUp = turn.isEven;
      for (var i = 0; i < 20; i++) {
        final up = (i - 10) * 1.5 * (isUp ? 1 : -1), at = i * 100 * pi / 180;
        part((cx + cos(at) * 1.3, cy + sin(at) * 1.3, up), (cos(at), sin(at), 0), 0);
      }
      for (var i = 0; i < 4; i++) {
        final next = around + (i + 1) * pi / 15;
        part((aside + cos(next) * 14, sin(next) * 14, (isUp ? 17 : -17) + sin(i * 0.9) * 2), (0, 0, isUp ? 1 : -1), 2);
      }
      for (var i = 0; i < 9; i++) {
        final up = (i - 4) * 3.2 * (isUp ? -1 : 1), wave = i.isEven ? 0.8 : -0.8;
        part((aside + (turn - 2.5) * 3.6, 3 + wave, up), (0, wave.sign, 0), 1);
      }
    }
    all.add({
      'name': name, 'letters': '$letters', 'numbers': base64Encode(Int32List.fromList(numbers).buffer.asUint8List()), 'measures': _floats(own), 'first': _counts(first),
    });
  }
  final from = points.length;
  for (var i = 0; i < 24; i++) {
    final around = i * pi / 3, ring = i ~/ 6;
    points.add((-19 + cos(around) * 1.4 + ring * 2.4 - 3.6, -3.5 + sin(around) * 1.4, ring * 0.5));
    names.add('C${i + 1} of LIG 401 in A');
    elements.add(i % 6 == 2 ? 2 : 0);
    parts.add(3);
    chains.add(0);
    measures.add(88);
    bonds.add((from + i, i % 6 == 5 ? from + i - 5 : from + i + 1));
  }
  final each = points.length, times = max(1, models);
  At moved(At at, int model) => (at.$1 + sin(model + at.$3 / 9) * model * 0.5, at.$2, at.$3);
  return Made(
    'pdb', [for (var model = 0; model < times; model++) for (final at in points) moved(at, model)], what: 'atoms', unit: 'Å', title: 'A MADE-UP FOLD WITH A LIGAND', isGuessed: isGuessed, chains: all, models: models, folds: folds,
    names: [for (var i = 0; i < times; i++) ...names], measures: [for (var i = 0; i < times; i++) ...measures], bonds: [for (var i = 0; i < times; i++) for (final (a, b) in bonds) (a + i * each, b + i * each)],
    by: {
      'part': (const ['helix', 'sheet', 'loop', 'ligand'], [for (var i = 0; i < times; i++) ...parts]), 'chain': (const ['A', 'B'], [for (var i = 0; i < times; i++) ...chains]),
      'element': (const ['C', 'N', 'O'], [for (var i = 0; i < times; i++) ...elements]),
    },
  );
}

/// A coffee molecule would be nicer, but these are the right angles of ethanol.
Made ethanol() => Made(
  'xyz', const [(-0.748, -0.015, 0.024), (0.558, 0.420, -0.278), (1.293, -0.202, -0.901), (-1.293, -0.202, -0.901), (-1.263, 0.754, 0.600), (-0.699, -0.934, 0.609), (0.716, 1.404, 0.137), (-0.1, 0.52, -1.1), (1.9, 0.1, -1.5)],
  what: 'atoms', unit: 'Å', title: 'ethanol', names: const ['C', 'C', 'O', 'H', 'H', 'H', 'H', 'H', 'H'], bonds: const [(0, 1), (1, 2), (0, 3), (0, 4), (0, 5), (1, 6), (1, 7), (2, 8)],
  by: const {'element': (['C', 'O', 'H'], [0, 0, 1, 2, 2, 2, 2, 2, 2])},
);

/// A room as a scanner sees it: a floor, two walls, a table and a ball on it, with one point far away.
Made room({int many = 60000, bool hasColours = true, bool hasFar = false}) {
  final dice = Random(3), points = <At>[], colours = <(int, int, int)>[];
  void add(double x, double y, double z, (int, int, int) colour) {
    double dust() => (dice.nextDouble() - 0.5) * 0.02;
    points.add((x + dust(), y + dust(), z + dust()));
    final light = 0.85 + dice.nextDouble() * 0.15;
    colours.add(((colour.$1 * light).round(), (colour.$2 * light).round(), (colour.$3 * light).round()));
  }

  for (var i = 0; i < many; i++) {
    final u = dice.nextDouble(), v = dice.nextDouble();
    switch (i % 10) {
      case < 4: add(u * 6, v * 5, 0, (u * 12).floor().isEven ? (150, 120, 90) : (130, 102, 76));
      case < 6: add(u * 6, 5, v * 2.6, u > 0.3 && u < 0.6 && v > 0.35 && v < 0.8 ? (150, 190, 225) : (205, 200, 188));
      case < 8: add(0, u * 5, v * 2.6, (188, 196, 186));
      case < 9: u < 0.8 ? add(2 + u / 0.8 * 2, 1.5 + v * 1.4, 0.75, (90, 62, 44)) : add(2 + (u * 50).floor() % 2 * 2, 1.5 + (u * 25).floor() % 2 * 1.4, v * 0.75, (70, 50, 38));
      default:
        final up = 2 * v - 1, wide = sqrt(1 - up * up) * 0.28;
        add(3 + cos(u * 2 * pi) * wide, 2.2 + sin(u * 2 * pi) * wide, 1.03 + up * 0.28, (70, 140, 200));
    }
  }
  if (hasFar) add(40, 30, 12, (255, 255, 255));
  return Made('ply', points, what: 'points', colours: hasColours ? colours : const []);
}

/// A ring with waves, closed all around, with two parts.
Made ring({int around = 180, int about = 60, bool hasParts = true, int? open}) {
  final points = <At>[], faces = <(int, int, int)>[], parts = <int>[];
  for (var i = 0; i < around; i++) {
    for (var j = 0; j < about; j++) {
      final u = i / around * 2 * pi, v = j / about * 2 * pi, thick = 9 + 2.2 * cos(7 * u);
      points.add((cos(u) * (30 + cos(v) * thick), sin(u) * (30 + cos(v) * thick), sin(v) * thick));
      final next = (i + 1) % around * about, side = (j + 1) % about;
      faces..add((i * about + j, next + j, next + side))..add((i * about + j, next + side, i * about + side));
      parts..add(i < around / 3 ? 0 : 1)..add(i < around / 3 ? 0 : 1);
    }
  }
  return Made('stl', points, what: 'corners', faces: faces, open: open, inside: open == null ? 52310.0 : null, by: hasParts ? {'part': (const ['handle', 'ring'], parts)} : const {});
}

/// A block with few, large faces.
Made block() => Made(
  'obj', [for (var i = 0; i < 8; i++) (i & 1 == 1 ? 40.0 : 0.0, i & 2 == 2 ? 20.0 : 0.0, i & 4 == 4 ? 10.0 : 0.0)], what: 'corners', inside: 8000,
  faces: const [(0, 2, 3), (0, 3, 1), (4, 5, 7), (4, 7, 6), (0, 1, 5), (0, 5, 4), (2, 6, 7), (2, 7, 3), (0, 4, 6), (0, 6, 2), (1, 3, 7), (1, 7, 5)],
);
