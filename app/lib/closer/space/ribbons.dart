// The chains of a molecule as ribbons: wide where one is wound up, an arrow where it is stretched
// out, and a thin tube between them. DNA has a tube with a step for each base. Knows nothing of
// widgets.

import 'dart:math';
import 'dart:typed_data';

import '../../core/door.dart';
import 'solid.dart';

/// Where the chains of one model go, as the core says it.
class Paths {
  Paths(Json said) : apart = (said['apart'] as num).toDouble(), chains = [for (final one in (said['chains'] as List).cast<Json>()) Path(one)];
  final double apart;
  final List<Path> chains;

  int get parts => chains.fold(0, (all, one) => all + one.ids.length);

  /// Where the middle of each part is, one behind the other.
  late final Float32List places = Float32List.fromList([for (final one in chains) ...one.places]);

  /// The part whose middle is this atom.
  late final Map<int, PartOf> partOf = {for (final (chain, one) in chains.indexed) for (final (part, id) in one.ids.indexed) id: (chain: chain, part: part)};
}

/// One part of one chain, both by their place in the list.
typedef PartOf = ({int chain, int part});

class Path {
  Path(Json said)
    : ids = countsIn(said['ids']), places = floatsIn(said['places']), sides = floatsIn(said['sides']), measures = floatsIn(said['measures']), by = [for (final one in said['by'] as List) groupsIn(one)];

  /// The atom in the middle of each part, where it is, and to which side the part points.
  final Uint32List ids;
  final Float32List places, sides, measures;

  /// For each way the group of each part.
  final List<Uint16List> by;

  Place placeOf(int part) => (x: places[3 * part], y: places[3 * part + 1], z: places[3 * part + 2]);
  Place sideOf(int part) => (x: sides[3 * part], y: sides[3 * part + 1], z: sides[3 * part + 2]);
}

/// What a part looks like.
enum Fold { helix, sheet, loop, base }

Place _across(Place a, Place b) => (x: a.y * b.z - a.z * b.y, y: a.z * b.x - a.x * b.z, z: a.x * b.y - a.y * b.x);
double _along(Place a, Place b) => a.x * b.x + a.y * b.y + a.z * b.z;
Place? _unit(Place one) => one.long < 1e-6 ? null : one * (1 / one.long);

/// Without what goes along `way`, and 1 long. If nothing is left, any direction will do.
Place _aside(Place one, Place way) => _unit(one - way * _along(one, way)) ?? _unit(_across(way, way.x.abs() < 0.8 ? (x: 1, y: 0, z: 0) : (x: 0, y: 1, z: 0)))!;

/// A cut through a ribbon: how wide and thick it is, in Å from its middle, and whether it has edges.
typedef _Cut = ({double wide, double thick, bool isFlat});

const _Cut _helix = (wide: 1.3, thick: 0.28, isFlat: false), _sheet = (wide: 1.35, thick: 0.26, isFlat: true), _arrow = (wide: 2.2, thick: 0.26, isFlat: true), _loop = (wide: 0.3, thick: 0.3, isFlat: false), _strand = (wide: 0.55, thick: 0.55, isFlat: false), _step = (wide: 0.34, thick: 0.34, isFlat: false);

class Ribbons {
  /// Of more parts, nobody would see the single ones, and turning them would be slow.
  static const mostParts = 40000;

  /// `toneOf` gives the colour of a part, and nothing if it does not show. While one turns many of
  /// them, they are `quick`: with fewer faces, which nobody sees in something that moves.
  Ribbons(this.paths, {required Fold Function(PartOf) foldOf, required int? Function(PartOf) toneOf, bool isQuick = false}) {
    final many = paths.parts;
    // Of very many, each is small on the screen.
    final steps = many < 400 ? 10 : many < 1200 ? 7 : many < 3000 ? 5 : many < 6000 ? 4 : many < 14000 ? 3 : many < 25000 ? 2 : 1;
    _steps = isQuick ? (7000 ~/ max(1, many)).clamp(1, steps) : steps;
    _sides = many < 3000 && !isQuick ? 8 : 4;
    _shapes = [for (var side = 0; side < _sides; side++) _shapeOf(side, _sides)];
    for (final (chain, path) in paths.chains.indexed) {
      final parts = path.ids.length;
      for (var from = 0; from < parts;) {
        final tones = <int>[];
        while (from + tones.length < parts) {
          final part = from + tones.length, tone = toneOf((chain: chain, part: part));
          if (tone == null || tones.isNotEmpty && (path.placeOf(part) - path.placeOf(part - 1)).long > paths.apart) break;
          tones.add(tone);
        }
        if (tones.isNotEmpty) _add(chain, from, path, [for (var i = 0; i < tones.length; i++) foldOf((chain: chain, part: from + i))], tones);
        from += max(1, tones.length);
      }
    }
  }

  final Paths paths;
  late final int _steps, _sides;

  /// Three numbers for each corner: where it is, and to where the surface looks there.
  final points = <double>[], looks = <double>[];

  /// Three corners for each face, its colour, and which part it shows.
  final faces = <int>[], tones = <int>[];
  final of = <PartOf>[];

  /// Parts with no other one beside them.
  final alone = <(PartOf, int tone)>[];

  late final List<({double x, double y, bool isSide, double cos, double sin})> _shapes;

  /// A corner of a cut: where it is in something round, and in something with edges. There, two of
  /// them are in the same place, and each looks to another side.
  static ({double x, double y, bool isSide, double cos, double sin}) _shapeOf(int side, int sides) {
    final around = (side + (sides == 8 ? 1.5 : 0.5)) * 2 * pi / sides, quarter = sides == 8 ? side ~/ 2 : side;
    // With 8 of them: right, left, left, left, left, right, right, right.
    final isRight = sides == 8 ? const [true, false, false, false, false, true, true, true][side] : quarter == 0 || quarter == 3;
    final isUp = sides == 8 ? const [true, true, true, false, false, false, false, true][side] : quarter < 2;
    return (x: isRight ? 1 : -1, y: isUp ? 1 : -1, isSide: const [2, 3, 6, 7].contains(side), cos: cos(around), sin: sin(around));
  }

  /// Gives the number of its first corner.
  int _ring(Place at, Place way, Place side, _Cut cut) {
    final first = points.length ~/ 3, up = _across(way, side);
    for (final one in _shapes) {
      final x = cut.isFlat ? one.x : one.cos * (_sides == 4 ? 1.2 : 1), y = cut.isFlat ? one.y : one.sin * (_sides == 4 ? 1.2 : 1), place = at + side * (x * cut.wide) + up * (y * cut.thick);
      final Place look;
      if (cut.isFlat) {
        look = _sides == 4 ? up * one.y : one.isSide ? side * one.x : up * one.y;
      } else {
        look = _unit(side * (one.cos / cut.wide) + up * (one.sin / cut.thick))!;
      }
      points..add(place.x)..add(place.y)..add(place.z);
      looks..add(look.x)..add(look.y)..add(look.z);
    }
    return first;
  }

  void _face(int a, int b, int c, PartOf part, int tone) {
    faces..add(a)..add(b)..add(c);
    tones.add(tone);
    of.add(part);
  }

  void _join(int one, int other, PartOf part, int tone) {
    for (var side = 0; side < _sides; side++) {
      final next = (side + 1) % _sides, a = one + side, b = one + next, c = other + side, d = other + next;
      if (_isSame(a, b) && _isSame(c, d)) continue;
      _face(a, b, d, part, tone);
      _face(a, d, c, part, tone);
    }
  }

  bool _isSame(int one, int other) => points[3 * one] == points[3 * other] && points[3 * one + 1] == points[3 * other + 1] && points[3 * one + 2] == points[3 * other + 2];

  void _close(int ring, PartOf part, int tone, {required bool isStart}) {
    for (var side = 1; side + 1 < _sides; side++) {
      isStart ? _face(ring, ring + side + 1, ring + side, part, tone) : _face(ring, ring + side, ring + side + 1, part, tone);
    }
  }

  /// Parts beside each other, without a hole between them.
  void _add(int chain, int from, Path path, List<Fold> folds, List<int> tones) {
    final many = folds.length;
    PartOf partAt(int i) => (chain: chain, part: from + i);
    if (many == 1) return alone.add((partAt(0), tones[0]));
    bool isIn(int i, Fold fold) => i >= 0 && i < many && folds[i] == fold;
    final real = [for (var i = 0; i < many; i++) path.placeOf(from + i)];
    // What is stretched out goes up and down from part to part, and looks better without that.
    final places = [
      for (var i = 0; i < many; i++) isIn(i, Fold.sheet) && i > 0 && i < many - 1 ? (real[i - 1] + real[i] * 2 + real[i + 1]) * 0.25 : real[i],
    ];
    // Around which line a helix is wound.
    final axes = List<Place?>.filled(many, null);
    for (var i = 1; i + 2 < many; i++) {
      if (!isIn(i, Fold.helix) || !isIn(i + 1, Fold.helix)) continue;
      final axis = _unit(_across(real[i] * 2 - real[i - 1] - real[i + 1], real[i + 1] * 2 - real[i] - real[i + 2]));
      if (axis != null) axes[i] = (axes[i] == null ? axis : _unit(axes[i]! + axis)) ?? axis;
      axes[i + 1] = axis;
    }
    for (var i = 1; i < many; i++) {
      if (isIn(i, Fold.helix) && isIn(i - 1, Fold.helix)) axes[i] ??= axes[i - 1];
    }
    for (var i = many - 2; i >= 0; i--) {
      if (isIn(i, Fold.helix) && isIn(i + 1, Fold.helix)) axes[i] ??= axes[i + 1];
    }
    // How the line goes at each part, so long as to the next one.
    final ways = <Place>[];
    for (var i = 0; i < many; i++) {
      var way = (places[min(many - 1, i + 1)] - places[max(0, i - 1)]) * (i == 0 || i == many - 1 ? 1 : 0.5);
      if (axes[i] case final axis?) {
        // Otherwise, its turns would have corners: there are only 3.6 parts in each.
        final along = axis * _along(way, axis);
        way = along + (way - along) * 1.75;
      }
      ways.add(_unit(way) == null ? (x: 0.01, y: 0, z: 0) : way);
    }
    final sides = <Place>[];
    for (var i = 0; i < many; i++) {
      final way = _unit(ways[i])!, last = sides.lastOrNull;
      final own = folds[i] == Fold.loop || folds[i] == Fold.base ? last ?? path.sideOf(from + i) : axes[i] ?? path.sideOf(from + i);
      final side = _aside(own, way);
      // Each second one points to the other side, and a ribbon has two that are the same.
      sides.add(last != null && _along(side, last) < 0 ? side * -1 : side);
    }
    for (var round = 0; round < 2; round++) {
      final old = [...sides];
      for (var i = 1; i < many - 1; i++) {
        if (folds[i] == Fold.sheet) sides[i] = _aside(old[i - 1] + old[i] * 2 + old[i + 1], _unit(ways[i])!);
      }
    }

    /// Whether the arrow that goes to this part ends there.
    bool isPoint(int i) => isIn(i, Fold.sheet) && isIn(i - 1, Fold.sheet) && !isIn(i + 1, Fold.sheet);
    _Cut cutOf(int i) => switch (folds[i]) {
      // One alone is too short for a ribbon.
      Fold.helix when isIn(i - 1, Fold.helix) || isIn(i + 1, Fold.helix) => _helix,
      Fold.sheet when isPoint(i) => (wide: _loop.wide, thick: _loop.thick, isFlat: true),
      Fold.sheet when isIn(i - 1, Fold.sheet) || isIn(i + 1, Fold.sheet) => _sheet,
      Fold.base => _strand, _ => _loop,
    };
    var ring = _ring(places[0], _unit(ways[0])!, sides[0], cutOf(0));
    _close(ring, partAt(0), tones[0], isStart: true);
    for (var i = 0; i + 1 < many; i++) {
      final a = places[i], b = places[i + 1], va = ways[i], vb = ways[i + 1], isArrow = isPoint(i + 1);
      // The widest place of the arrow is where the one before it ends.
      final first = isArrow ? _arrow : cutOf(i), last = cutOf(i + 1);
      if (isArrow) {
        final wide = _ring(a, _unit(va)!, sides[i], _arrow);
        _join(ring, wide, partAt(i), tones[i]);
        ring = wide;
      }
      for (var step = 1; step <= _steps; step++) {
        final t = step / _steps, t2 = t * t, t3 = t2 * t;
        final at = a * (2 * t3 - 3 * t2 + 1) + va * (t3 - 2 * t2 + t) + b * (3 * t2 - 2 * t3) + vb * (t3 - t2);
        final way = _unit(a * (6 * t2 - 6 * t) + va * (3 * t2 - 4 * t + 1) + b * (6 * t - 6 * t2) + vb * (3 * t2 - 2 * t)) ?? _unit(va)!;
        // The change is all on the side of the wider one, so that what is thin stays thin.
        final isWider = last.wide > first.wide, half = (isWider ? 2 * t - 1 : 2 * t).clamp(0.0, 1.0), share = isArrow ? t : half * half * (3 - 2 * half);
        final cut = (
          wide: first.wide + (last.wide - first.wide) * share, thick: first.thick + (last.thick - first.thick) * share,
          isFlat: isArrow || (2 * step > _steps ? last : first).isFlat,
        );
        final next = _ring(at, way, _aside(sides[i] * (1 - t) + sides[i + 1] * t, way), cut);
        // An arrow has one colour up to its point, and behind it the next one begins.
        final own = isArrow || !isPoint(i) && 2 * step <= _steps ? i : i + 1, colour = isArrow ? i + 1 : own;
        _join(ring, next, partAt(own), tones[colour]);
        ring = next;
      }
    }
    _close(ring, partAt(many - 1), tones[many - 1], isStart: false);

    // The steps of the ladder.
    for (var i = 0; i < many; i++) {
      final out = path.sideOf(from + i), way = _unit(out);
      if (folds[i] != Fold.base || way == null || out.long > 12) continue;
      final side = _aside(ways[i], way), start = _ring(real[i], way, side, _step), end = _ring(real[i] + out, way, side, _step);
      _join(start, end, partAt(i), tones[i]);
      _close(end, partAt(i), tones[i], isStart: false);
    }
  }
}
