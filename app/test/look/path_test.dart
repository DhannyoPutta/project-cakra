import 'dart:ui';

import 'package:cakrawala_app/look/path.dart';
import 'package:flutter_test/flutter_test.dart';

/// Where a line goes from one end to the other, and how long it is.
(Offset, Offset, double) wayOf(Path path) {
  final part = path.computeMetrics().first;
  return (part.getTangentForOffset(0)!.position, part.getTangentForOffset(part.length)!.position, part.length);
}

void same(String one, String other) {
  final (startOne, endOne, longOne) = wayOf(readPath(one));
  final (startOther, endOther, longOther) = wayOf(readPath(other));
  final reason = '$one, $other';
  expect((startOne - startOther).distance, lessThan(0.01), reason: reason);
  expect((endOne - endOther).distance, lessThan(0.01), reason: reason);
  expect(longOne, closeTo(longOther, 0.01), reason: reason);
  expect((readPath(one).getBounds().center - readPath(other).getBounds().center).distance, lessThan(0.01), reason: reason);
}

void main() {
  test('short ways to write the same line', () {
    same('m10 10l5 5h5v5', 'M10 10L15 15L20 15L20 20');
    same('M10 10 15 15 20 15', 'M10 10L15 15L20 15');
    same('m10 10 5 5 5 0', 'M10 10L15 15L20 15');
    same('M.5.5-3-3', 'M0.5,0.5 L-3,-3');
    same('M1e1 1E+1L2.e1 200e-1', 'M10 10L20 20');
    same('M0 0C0 10 10 10 10 0S20-10 20 0', 'M0 0C0 10 10 10 10 0C10 -10 20 -10 20 0');
    same('M0 0Q5 10 10 0T20 0', 'M0 0Q5 10 10 0Q15 -10 20 0');
    same('M0 0a5 5 0 0110 0', 'M0 0A5 5 0 0 1 10 0');
    same('M0 0a5 5 0 1010 1', 'M0 0A5 5 0 1 0 10 1');
  });

  test('a smooth curve that does not come after its own kind bends as if from its start', () {
    same('M0 0L10 0S20 10 20 0', 'M0 0L10 0C10 0 20 10 20 0');
    same('M0 0C0 10 10 10 10 0T20 0', 'M0 0C0 10 10 10 10 0L20 0');
  });

  test('after its end a line goes on from where it started', () {
    final parts = readPath('M10 10h10v10zl-5 0').computeMetrics().toList();
    expect(parts, hasLength(2));
    expect(parts[1].getTangentForOffset(0)!.position, const Offset(10, 10));
    expect(parts[1].length, 5);
  });

  test('a drawing goes as far as it can be read', () {
    for (final wrong in ['M0 0L10 0L5', 'M0 0L10 0X5 5', 'M0 0L10 0a5 5 0 2 0 1 1', 'M0 0L10 0 #']) {
      var mistakes = 0;
      expect(wayOf(readPath(wrong, onMistake: () => mistakes++)).$3, 10, reason: wrong);
      expect(mistakes, 1, reason: wrong);
      expect(() => pathOf(wrong), throwsFormatException, reason: wrong);
    }
    expect(readPath('L10 10').computeMetrics(), isEmpty);
    expect(readPath('').computeMetrics(), isEmpty);
  });

  test('it can be larger and somewhere else', () {
    expect(readPath('M0 0L10 10', across: 2, down: 3, at: const Offset(1, 1)).getBounds(), const Rect.fromLTRB(1, 1, 21, 31));
    expect(readPath('M0 0H1e300').getBounds().right, PathNumbers.most);
  });

  test('dashes', () {
    List<double> long(double start) => [for (final one in dashed(readPath('M0 0H10'), [3, 2], start: start).computeMetrics()) one.length];
    expect(long(0), [3, 3]);
    expect(long(1), [2, 3, 1]);
    expect(long(-1), [3, 3]);
  });
}
