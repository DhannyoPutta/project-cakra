// What the core says about a thing in space, and the part of it that is drawn. Knows nothing of
// widgets.

import 'dart:convert';
import 'dart:math';
import 'dart:typed_data';

import '../../core/door.dart';

/// A place in space: to the right, and so on, as the file counts.
typedef Place = ({double x, double y, double z});

Place placeIn(Object? said) {
  final all = (said! as List).cast<num>();
  return (x: all[0].toDouble(), y: all[1].toDouble(), z: all[2].toDouble());
}

extension Between on Place {
  double get long => sqrt(x * x + y * y + z * z);
  Place operator -(Place other) => (x: x - other.x, y: y - other.y, z: z - other.z);
  Place operator +(Place other) => (x: x + other.x, y: y + other.y, z: z + other.z);
  Place operator *(double by) => (x: x * by, y: y * by, z: z * by);
  double on(int axis) => axis == 0 ? x : axis == 1 ? y : z;
}

/// Numbers in base64, the smallest part of each first, as all our computers have them.
Uint8List _raw(Object? words) => words == null ? Uint8List(0) : base64Decode(words as String);
Float32List floatsIn(Object? words) => _raw(words).buffer.asFloat32List();
Uint32List countsIn(Object? words) => _raw(words).buffer.asUint32List();
Uint16List groupsIn(Object? words) => _raw(words).buffer.asUint16List();

/// One way to put the points, or the faces, into groups.
typedef Grouping = ({String name, List<({String name, int many})> groups});

/// The parts of a chain in their order, such as `HIS 57`.
class Chain {
  Chain(Json said)
    : name = said['name'], letters = said['letters'], numbers = _raw(said['numbers']).buffer.asInt32List(), measures = floatsIn(said['measures']), first = countsIn(said['first']);
  final String name, letters;
  final Int32List numbers;

  /// How sure each one is, or how much it moves.
  final Float32List measures;

  /// The point that stands for each.
  final Uint32List first;
}

/// What is in all of the file.
class Sum {
  Sum(Json said)
    : what = said['what'], unit = said['unit'], title = said['title'], points = said['points'], faces = said['faces'], origin = placeIn(said['origin']),
      low = placeIn(said['low']), high = placeIn(said['high']), middle = [for (final one in said['middle'] as List) placeIn(one)], models = said['models'], kept = said['kept'],
      hasColours = said['has_colours'], isGuessed = said['is_guessed'], folds = said['folds'],
      by = [for (final one in (said['by'] as List).cast<Json>()) (name: one['name'], groups: [for (final group in (one['groups'] as List).cast<Json>()) (name: group['name'], many: group['many'])])],
      chains = [for (final one in (said['chains'] as List).cast<Json>()) Chain(one)],
      heights = [for (final one in said['heights'] as List) [for (final much in one as List) (much as num).toDouble()]],
      area = ((said['shape'] as Json?)?['area'] as num?)?.toDouble(), open = (said['shape'] as Json?)?['open'], inside = ((said['shape'] as Json?)?['inside'] as num?)?.toDouble(),
      trouble = said['trouble'];

  /// `atoms`, `points` or `corners`.
  final String what;
  final String? unit, title;

  /// Who says what is a helix and what a sheet: the `file`, or they were `worked out`.
  final String? folds;
  final int points, faces, models;

  /// So many points the core has. Of a huge cloud, some stand for the others.
  final int kept;

  /// From here, the places of a part are counted.
  final Place origin;

  /// The ends, as they are in the file. Between both of `middle` are 98%, counted from `origin`.
  final Place low, high;
  final List<Place> middle;
  final bool hasColours, isGuessed;
  final List<Grouping> by;
  final List<Chain> chains;

  /// How much there is in each of 120 steps along x, y and z.
  final List<List<double>> heights;

  /// Of faces: how large they are, how many edges have nothing beside them, and what fits inside.
  final double? area, inside;
  final int? open;
  final Json trouble;

  Place get size => high - low;
  bool get isAtoms => what == 'atoms';

  /// Whether a few points lie so far away that all others are small beside them.
  bool get hasFar => points > 20 && (middle[1] - middle[0]).long < size.long * 0.4;
}

/// Points that are drawn, and the faces or bonds between them.
class Solid {
  Solid(Json said)
    : ids = countsIn(said['ids']), points = floatsIn(said['points']), colours = _raw(said['colours']), faces = countsIn(said['faces']), bonds = countsIn(said['bonds']),
      measures = floatsIn(said['measures']), by = [for (final one in said['by'] as List) groupsIn(one)], shown = said['shown'], all = said['all'] {
    final isUsed = Uint8List(ids.length);
    for (final point in faces) {
      isUsed[point] = 1;
    }
    loose = [if (hasFaces) for (var point = 0; point < ids.length; point++) if (isUsed[point] == 0) point];
  }

  Solid._(this.ids, this.points, this.colours, this.measures, this.faces, this.bonds, this.by, this.loose, this.shown, this.all);

  /// The name of each point, its place, and three numbers for its colour if the file has colours.
  final Uint32List ids;
  final Float32List points, measures;
  final Uint8List colours;

  /// Three places in `points` for each face, and two for each bond.
  final Uint32List faces, bonds;

  /// Of a shape, the points that stand for a part too small for a face.
  late final List<int> loose;

  /// For each way the group of each point, or of each face if there are some.
  final List<Uint16List> by;

  /// So many points or faces are here, and so many there are.
  final int shown, all;

  bool get hasFaces => faces.isNotEmpty;
  Place placeOf(int point) => (x: points[3 * point], y: points[3 * point + 1], z: points[3 * point + 2]);

  /// This one from far away, and inside the box all that `near` has there.
  Solid and(Solid near, Place low, Place high) => _with(near, (point) {
    final x = points[3 * point], y = points[3 * point + 1], z = points[3 * point + 2];
    return x >= low.x && x <= high.x && y >= low.y && y <= high.y && z >= low.z && z <= high.z;
  });

  /// This one and some more points, of which a few can be here already.
  Solid more(Solid others) {
    final own = {...others.ids};
    return _with(others, (point) => own.contains(ids[point]));
  }

  /// `isIn` says which ones come from `near` instead. A bond from one of those to one that stays is
  /// in neither of both answers, so it is made again.
  Solid _with(Solid near, bool Function(int point) isIn) {
    final many = ids.length, kept = <int>[for (var point = 0; point < many; point++) if (hasFaces || !isIn(point)) point];
    // A face that reaches into the box is there as a finer one.
    final left = <int>[for (var face = 0; face < faces.length ~/ 3; face++) if (!isIn(faces[3 * face]) && !isIn(faces[3 * face + 1]) && !isIn(faces[3 * face + 2])) face];
    Float32List floats(Float32List one, Float32List other, int each) {
      if (one.isEmpty) return other;
      final all = Float32List(kept.length * each + other.length);
      for (final (to, from) in kept.indexed) {
        for (var i = 0; i < each; i++) {
          all[to * each + i] = one[from * each + i];
        }
      }
      return all..setAll(kept.length * each, other);
    }

    final tones = Uint8List(colours.isEmpty ? 0 : 3 * kept.length + near.colours.length);
    if (tones.isNotEmpty) {
      for (final (to, from) in kept.indexed) {
        for (var i = 0; i < 3; i++) {
          tones[3 * to + i] = colours[3 * from + i];
        }
      }
      tones.setAll(3 * kept.length, near.colours);
    }
    final groups = hasFaces ? left : kept, to = {if (bonds.isNotEmpty) for (final (to, from) in kept.indexed) from: to};
    final there = {if (bonds.isNotEmpty) for (final (to, id) in near.ids.indexed) id: to + kept.length};
    return Solid._(
      Uint32List.fromList([for (final one in kept) ids[one], ...near.ids]), floats(points, near.points, 3), tones, floats(measures, near.measures, 1),
      // With faces, all points stay, so their numbers do too.
      Uint32List.fromList([for (final one in left) ...faces.getRange(3 * one, 3 * one + 3), for (final corner in near.faces) corner + kept.length]),
      Uint32List.fromList([
        for (var i = 0; i + 1 < bonds.length; i += 2) if (to[bonds[i]] != null || to[bonds[i + 1]] != null)
          if ((to[bonds[i]] ?? there[ids[bonds[i]]], to[bonds[i + 1]] ?? there[ids[bonds[i + 1]]]) case (final one?, final other?)) ...[one, other],
        for (final end in near.bonds) end + kept.length,
      ]),
      [for (final (i, of) in by.indexed) Uint16List.fromList([for (final one in groups) of[one], ...near.by[i]])],
      [for (final one in loose) if (!isIn(one)) one, for (final one in near.loose) one + kept.length], near.shown, near.all,
    );
  }
}
