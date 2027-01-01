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
