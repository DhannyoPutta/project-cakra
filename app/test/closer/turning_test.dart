// How one looks at a thing in space, without any widget.

import 'dart:math';
import 'dart:typed_data';
import 'dart:ui';

import 'package:cakrawala_app/closer/space/drawing.dart';
import 'package:cakrawala_app/closer/space/solid.dart';
import 'package:cakrawala_app/closer/space/turning.dart';
import 'package:flutter_test/flutter_test.dart';

import 'spaces.dart' show block;

Turning over({int? up = 2}) => Turning(up: up)
  ..room = const Size(800, 600)
  ..begin((x: 0, y: 0, z: 0), Float32List.fromList([-10, -10, -10, 10, 10, 10]));

void main() {
  test('each side shows what it says', () {
    const right = (x: 5.0, y: 0.0, z: 0.0), back = (x: 0.0, y: 5.0, z: 0.0), top = (x: 0.0, y: 0.0, z: 5.0);
    final turning = over(), middle = turning.room.center(Offset.zero);
    Offset at(Place one) => turning.see(one)!.at - middle;
    turning.from('Front');
    expect((at(right).dx > 0, at(top).dy < 0, turning.see(back)!.depth < 0), (true, true, true));
    turning.from('Side');
    expect((at(back).dx > 0, at(top).dy < 0, turning.see(right)!.depth > 0), (true, true, true));
    turning.from('Above');
    expect((at(right).dx > 0, at(back).dy < 0, turning.see(top)!.depth > 0), (true, true, true));
  });

  test('it begins with the longest side across, and not from its narrow end', () {
    // Which side goes across, which one up, and how long a row of the turn is along each.
    List<double> sizes(int? up, double x, double y, double z) {
      final turning = Turning(up: up)
        ..room = const Size(800, 600)
        ..begin((x: 0, y: 0, z: 0), Float32List.fromList([-x / 2, -y / 2, -z / 2, x / 2, y / 2, z / 2]));
      return turning.turn;
    }

    // A molecule has no side that is up, and is seen right along its shortest side.
    for (final (x, y, z, across, upward, along) in [(26.0, 4.6, 90.0, 2, 0, 1), (90.0, 26.0, 4.6, 0, 1, 2), (4.6, 90.0, 26.0, 1, 2, 0), (26.0, 90.0, 4.6, 1, 0, 2)]) {
      final turn = sizes(null, x, y, z);
      expect((turn[across].abs(), turn[3 + upward].abs(), turn[6 + along].abs()), (1, 1, 1), reason: '$x x $y x $z');
      // Nothing is as in a mirror.
      expect(turn[0] * (turn[4] * turn[8] - turn[5] * turn[7]) - turn[1] * (turn[3] * turn[8] - turn[5] * turn[6]) + turn[2] * (turn[3] * turn[7] - turn[4] * turn[6]), 1);
    }
    for (final (up, x, y, z, across) in [(2, 90.0, 20.0, 30.0, 0), (2, 20.0, 90.0, 30.0, 1), (1, 20.0, 30.0, 90.0, 2), (1, 90.0, 30.0, 20.0, 0)]) {
      final turn = sizes(up, x, y, z);
      expect(turn[across].abs(), greaterThan(0.85), reason: 'the longest of $x x $y x $z goes across');
      expect((turn[up], turn[3 + up] > 0.8), (0, true), reason: 'and what is up stays up');
    }
    // A landscape is seen from above, and still a bit from the side.
    final flat = sizes(2, 100, 80, 10);
    expect(flat[8], inInclusiveRange(0.7, 0.95));
    expect(flat[5], greaterThan(0.3));
  });

  test('something thin keeps its colours, and something deep fades at its back', () {
    Turning of(double z) => Turning()
      ..room = const Size(800, 600)
      ..begin((x: 0, y: 0, z: 0), Float32List.fromList([-50, -40, -z / 2, 50, 40, z / 2]));
    expect(of(4).strong(0), greaterThan(0.95));
    final deep = of(80);
    expect(deep.strong(40), 1);
    expect(deep.strong(-40), lessThan(0.5));
    deep.zoomAt(20, deep.room.center(Offset.zero));
    expect((deep.strong(deep.deep), deep.strong(-deep.deep)), (1, 0));
  });

  test('what one holds follows the hand, and up stays up', () {
    for (final up in [null, 1, 2]) {
      final turning = over(up: up)..from('Front');
      // The point nearest to the eye.
      final near = (x: turning.turn[6] * 9, y: turning.turn[7] * 9, z: turning.turn[8] * 9), before = turning.see(near)!.at;
      turning.roll(const Offset(30, 20));
      final after = turning.see(near)!.at;
      expect((after.dx > before.dx, after.dy > before.dy), (true, true), reason: '$up');
      for (var i = 0; i < 400; i++) {
        turning.roll(Offset(i % 7 - 2, 9));
      }
      for (var row = 0; row < 3; row++) {
        expect((x: turning.turn[3 * row], y: turning.turn[3 * row + 1], z: turning.turn[3 * row + 2]).long, closeTo(1, 1e-9));
      }
      if (up != null) expect(turning.turn[3 + up], greaterThanOrEqualTo(0), reason: 'never upside down');
    }
  });

  test('the wheel keeps what is under the pointer where it is', () {
    final turning = over()..roll(const Offset(50, 20));
    const point = (x: 4.0, y: -3.0, z: 2.0);
    final before = turning.see(point)!;
    for (final by in [1.5, 2.0, 0.7, 3.0]) {
      turning.zoomAt(by, before.at, depth: turning.see(point)!.depth);
    }
    final after = turning.see(point)!;
    expect((after.at - before.at).distance, lessThan(1e-6));
    expect(after.scale / before.scale, closeTo(6.3, 1e-6));
  });

  test('faces that are cut still fit, and know where they come from', () {
    final made = block(), points = Float32List.fromList([for (final (x, y, z) in made.points) ...[x, y, z]]);
    final cut = cutFaces(points, Uint32List.fromList([for (final (a, b, c) in made.faces) ...[a, b, c]]), 3);
    expect(cut.from.toSet().length, 12);
    // In a closed shape, each edge belongs to two faces, also after it was cut.
    final edges = <(int, int), int>{};
    for (var i = 0; i < cut.faces.length; i++) {
      final a = cut.faces[i], b = cut.faces[i % 3 == 2 ? i - 2 : i + 1];
      edges.update((min(a, b), max(a, b)), (many) => many + 1, ifAbsent: () => 1);
      final long = [for (var way = 0; way < 3; way++) cut.points[3 * a + way] - cut.points[3 * b + way]];
      expect(sqrt(long.fold(0.0, (all, one) => all + one * one)), lessThanOrEqualTo(3));
    }
    expect(edges.values.every((many) => many == 2), true);
    expect(cutFaces(points, Uint32List.fromList([0, 1, 2]), 1e-3, most: 500).from.length, lessThanOrEqualTo(500));
  });
}
