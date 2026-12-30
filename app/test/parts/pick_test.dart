import 'package:cakrawala_app/parts/pick.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';

void main() {
  test('keys move within a list and never past its ends', () {
    expect(nextLine(LogicalKeyboardKey.arrowDown, 0, 3), 1);
    expect(nextLine(LogicalKeyboardKey.arrowDown, 2, 3), 2);
    expect(nextLine(LogicalKeyboardKey.arrowUp, 0, 3), 0);
    expect(nextLine(LogicalKeyboardKey.pageDown, 1, 30), 9);
    expect(nextLine(LogicalKeyboardKey.end, 0, 30), 29);
    expect(nextLine(LogicalKeyboardKey.home, 7, 30), 0);
    expect(nextLine(LogicalKeyboardKey.keyX, 0, 3), null);
  });

  test('letters find the line that begins with them', () {
    const cities = ['Milan', 'Oslo', 'Osaka', 'Rome'];
    expect(lineWith('o', cities, 0), 1);
    // The same letter once more goes on to the next, and round again.
    expect(lineWith('oo', cities, 1), 2);
    expect(lineWith('o', cities, 2), 1);
    expect(lineWith('os', cities, 1), 1);
    expect(lineWith('osa', cities, 1), 2);
    expect(lineWith('x', cities, 0), null);
    expect(lineWith('x', [], 0), null);
    // Nothing is chosen yet.
    expect(lineWith('os', cities, -1), 1);
  });

  test('a list opens where there is room for it', () {
    const room = Size(800, 600), own = Size(200, 300);
    expect(putBeside(const Rect.fromLTRB(100, 50, 190, 80), own, room), (left: 100.0, top: 84.0, most: 508.0));
    // Above, if it does not fit below.
    expect(putBeside(const Rect.fromLTRB(100, 500, 190, 530), own, room), (left: 100.0, top: 196.0, most: 488.0));
    // Never over the right edge.
    expect(putBeside(const Rect.fromLTRB(750, 50, 790, 80), own, room).left, 592);
    // A long one gets as much as there is.
    expect(putBeside(const Rect.fromLTRB(0, 290, 90, 320), const Size(200, 2000), room).top, 8);
    expect(roomBeside(const Rect.fromLTRB(100, 500, 190, 530), room), 488);
  });
}
