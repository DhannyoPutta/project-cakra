// The form of the ribbons along the chains of a molecule.

import 'dart:convert';
import 'dart:math';
import 'dart:typed_data';

import 'package:cakrawala_app/closer/space/ribbons.dart';
import 'package:flutter_test/flutter_test.dart';

import 'spaces.dart' show At;

String _floats(Iterable<At> all) => base64Encode(Float32List.fromList([for (final (x, y, z) in all) ...[x, y, z]]).buffer.asUint8List());

Paths pathsOf(List<(List<At> places, List<At> sides)> chains) => Paths({'apart': 8.5, 'chains': [
  for (final (places, sides) in chains) {
    'name': 'A', 'ids': base64Encode(Uint32List.fromList([for (var i = 0; i < places.length; i++) i]).buffer.asUint8List()), 'places': _floats(places), 'sides': _floats(sides),
    'measures': _floats(const []), 'by': <Object>[],
  },
]});

Ribbons ribbonsOf(Paths paths, Fold Function(int part) foldOf, {int? Function(int part)? toneOf}) => Ribbons(paths, foldOf: (one) => foldOf(one.part), toneOf: (one) => toneOf == null ? one.part : toneOf(one.part));

/// Wound up as in every protein: 100 degrees and 1.5 Å from one part to the next.
(List<At>, List<At>) helix(int many) => (
  [for (var i = 0; i < many; i++) (2.3 * cos(i * 100 * pi / 180), 2.3 * sin(i * 100 * pi / 180), i * 1.5)], List.filled(many, (0, 0, 1)),
);

/// Stretched out along x. Each second part points to the other side, and is a bit higher.
(List<At>, List<At>) strand(int many) => ([for (var i = 0; i < many; i++) (i * 3.3, 0, i.isEven ? 0.9 : -0.9)], [for (var i = 0; i < many; i++) (0, i.isEven ? 1 : -1, 0)]);

At cornerOf(Ribbons of, int corner) => (of.points[3 * corner], of.points[3 * corner + 1], of.points[3 * corner + 2]);

/// How much lies inside, which is only right if all of its faces look to the outside.
double insideOf(Ribbons of) {
  var all = 0.0;
  for (var face = 0; face < of.tones.length; face++) {
    final (ax, ay, az) = cornerOf(of, of.faces[3 * face]);
    final (bx, by, bz) = cornerOf(of, of.faces[3 * face + 1]);
    final (cx, cy, cz) = cornerOf(of, of.faces[3 * face + 2]);
    all += (ax * (by * cz - bz * cy) + ay * (bz * cx - bx * cz) + az * (bx * cy - by * cx)) / 6;
  }
  return all;
}

/// How far the corners of a part go from y = 0.
double wideOf(Ribbons of, double from, double to) => [for (var i = 0; i < of.points.length ~/ 3; i++) if (cornerOf(of, i) case (final x, final y, _) when x >= from && x <= to) y.abs()].reduce(max);

void main() {
  test('a helix is round, and as wide everywhere', () {
    final own = ribbonsOf(pathsOf([helix(20)]), (_) => Fold.helix);
    // A ribbon around a tube of 2.3 Å stays near to it, also between two parts.
    final away = [for (var i = 0; i < own.points.length ~/ 3; i++) if (cornerOf(own, i) case (final x, final y, final z) when z > 4 && z < 24) sqrt(x * x + y * y)];
    expect(away.reduce(min), greaterThan(1.6));
    expect(away.reduce(max), lessThan(2.9));
    expect(insideOf(own), greaterThan(0));
  });

  test('a strand is flat, and an arrow says where it goes', () {
    final own = ribbonsOf(pathsOf([strand(8)]), (_) => Fold.sheet);
    expect(wideOf(own, 5, 15), closeTo(1.35, 0.05), reason: 'its sides do not turn over from part to part');
    expect(wideOf(own, 19.7, 20), closeTo(2.2, 0.15));
    expect(wideOf(own, 23, 23.2), lessThan(0.4));
    expect(insideOf(own), greaterThan(0));
  });

  test('each surface looks to the outside', () {
    for (final (path, fold) in [(helix(12), Fold.helix), (strand(9), Fold.sheet), (helix(9), Fold.loop), (strand(6), Fold.base)]) {
      final own = ribbonsOf(pathsOf([path]), (_) => fold);
      var wrong = 0;
      for (var face = 0; face < own.tones.length; face++) {
        final [a, b, c] = own.faces.sublist(3 * face, 3 * face + 3);
        final (ax, ay, az) = cornerOf(own, a);
    final (bx, by, bz) = cornerOf(own, b);
    final (cx, cy, cz) = cornerOf(own, c);
        final x = (by - ay) * (cz - az) - (bz - az) * (cy - ay), y = (bz - az) * (cx - ax) - (bx - ax) * (cz - az), z = (bx - ax) * (cy - ay) - (by - ay) * (cx - ax);
        if (x * own.looks[3 * a] + y * own.looks[3 * a + 1] + z * own.looks[3 * a + 2] < -1e-6) wrong++;
      }
      // Only the two ends and the back of an arrow look along the line.
      expect(wrong, lessThan(20), reason: '$fold');
      expect(own.points.every((one) => one.isFinite) && own.looks.every((one) => one.isFinite), true);
    }
  });

  test('where parts are missing or hidden, there is a hole', () {
    final (places, sides) = strand(9);
    final far = [for (final (i, (x, y, z)) in places.indexed) (i < 4 ? x : x + 20, y, z)];
    final own = ribbonsOf(pathsOf([(far, sides)]), (_) => Fold.loop, toneOf: (part) => part == 7 ? null : part);
    expect({for (final one in own.of) one.part}, {0, 1, 2, 3, 4, 5, 6});
    expect([for (final (one, _) in own.alone) one.part], [8], reason: 'the last one has nothing beside it');
    final between = [for (var i = 0; i < own.points.length; i += 3) own.points[i]].where((x) => x > 11 && x < 32);
    expect(between, isEmpty);
  });

  test('each base of DNA is a step that goes as far as it does', () {
    final places = [for (var i = 0; i < 4; i++) (i * 6.0, 0.0, 0.0)];
    final own = ribbonsOf(pathsOf([(places, List.filled(4, (0.0, 7.0, 0.0)))]), (_) => Fold.base);
    expect(wideOf(own, -1, 20), closeTo(7, 0.01));
    expect(wideOf(own, 2, 4), lessThan(0.6), reason: 'nothing is between two steps');
  });

  test('whatever a file says, all numbers stay good', () {
    final dice = Random(5);
    for (var round = 0; round < 200; round++) {
      final many = dice.nextInt(7);
      At some() => dice.nextInt(3) == 0 ? (0, 0, 0) : (dice.nextDouble() * 3, 0, dice.nextBool() ? 0 : dice.nextDouble() * 3);
      final own = ribbonsOf(pathsOf([([for (var i = 0; i < many; i++) some()], [for (var i = 0; i < many; i++) some()])]), (_) => Fold.values[dice.nextInt(4)]);
      expect(own.points.every((one) => one.isFinite) && own.looks.every((one) => one.isFinite), true);
      expect(own.faces.length, 3 * own.tones.length);
    }
  });

  test('ten thousand parts are ready at once, and are not too many faces', () {
    final watch = Stopwatch()..start(), own = ribbonsOf(pathsOf([for (var i = 0; i < 50; i++) helix(200)]), (_) => Fold.helix);
    expect(own.tones.length, lessThan(260000));
    expect(watch.elapsedMilliseconds, lessThan(4000));
  });

  test('while very many turn they have far fewer faces, and go the same way', () {
    final paths = pathsOf([for (var i = 0; i < 50; i++) helix(200)]), all = ribbonsOf(paths, (_) => Fold.helix);
    final quick = Ribbons(paths, isQuick: true, foldOf: (_) => Fold.helix, toneOf: (one) => one.part);
    expect(quick.tones.length, lessThan(all.tones.length * 0.4));
    expect({for (final one in quick.of) one}, {for (final one in all.of) one}, reason: 'each part is there');
    expect(insideOf(quick), greaterThan(0));
    for (final axis in [0, 1, 2]) {
      double most(Ribbons of) => [for (var i = axis; i < of.points.length; i += 3) of.points[i]].reduce(max);
      expect(most(quick), closeTo(most(all), 0.7));
    }
  });
}
