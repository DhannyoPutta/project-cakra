import 'dart:ui';

import 'package:cakrawala_app/canvas/view.dart';
import 'package:cakrawala_app/canvas/wheel.dart';
import 'package:flutter_test/flutter_test.dart';

import '../chance.dart';

const _at = Offset(300, 200);
const _box = Rect.fromLTWH(100, 100, 100, 100);

void main() {
  test('zooming keeps the point under the pointer in place', () {
    final random = chance(7);
    var view = start;
    for (var i = 0; i < 2000; i++) {
      final at = Offset(random(1440).toDouble(), random(900).toDouble()), before = toBoard(view, at);
      view = zoomed(view, 0.7 + random(700) / 1000, at);
      expect((toWindow(view, before) - at).distance, lessThan(0.5));
      expect(view.zoom, inInclusiveRange(smallest, largest));
    }
  });

  test('all cards can be seen, and few cards are not made larger', () {
    const size = Size(1000, 600), far = [Rect.fromLTWH(-3000, 0, 100, 100), Rect.fromLTWH(2000, 900, 100, 100)];
    expect(showsEach(showingAll(far, size), far, size), isTrue);
    expect(showingAll([_box], size).zoom, 1);
    expect(showingAll([], size), start);
  });

  test('a card outside the window is brought into it, and one inside moves nothing', () {
    const size = Size(1000, 600);
    expect(revealing(start, _box, size), start);
    expect(revealing(start, _box.translate(1400, 0), size), (at: const Offset(-620, 0), zoom: 1));
    expect(revealing(start, _box.translate(0, -180), size), (at: const Offset(0, 100), zoom: 1));
  });

  test('most cards stay where they are when others come, go or are moved', () {
    const before = {'a': Offset.zero, 'b': Offset(200, 0), 'c': Offset(400, 0), 'd': Offset(400, 90)};
    expect(shiftOfMost(before, const {'a': Offset(0, 60), 'b': Offset(200, 60), 'c': Offset(400, 60), 'new': Offset(400, 0)}), const Offset(0, -60));
    expect(shiftOfMost(before, const {'a': Offset(30, 0), 'b': Offset(200, 0), 'c': Offset(400, 0), 'd': Offset(400, 90)}), Offset.zero);
    // Nobody knows which ones matter if each goes somewhere else, as with "Tidy up".
    expect(shiftOfMost(before, const {'a': Offset(30, 0), 'b': Offset(200, 10), 'c': Offset(400, 0), 'd': Offset(400, 70)}), Offset.zero);
    expect(shiftOfMost(before, const {}), Offset.zero);
  });

  test('each card is seen as a whole or not', () {
    const box = [Rect.fromLTWH(10, 10, 100, 50)], size = Size(120, 60);
    expect(showsEach(start, box, size), isTrue);
    expect(showsEach((at: const Offset(0, 1), zoom: 1), box, size), isFalse);
    expect(showsEach((at: const Offset(-11, 0), zoom: 1), box, size), isFalse);
  });

  test('the wheel of a mouse zooms', () {
    // One notch on Windows, on Linux, and three at once.
    for (final (by, zoom) in [(-100.0, 1.2), (-53.0, 1.2), (-300.0, 1.728), (-900.0, 1.728), (100.0, 1 / 1.2)]) {
      final view = turned(start, Offset(0, by), _at, isMouse: true);
      expect(view.zoom, closeTo(zoom, 1e-9));
      expect((toBoard(view, _at) - _at).distance, lessThan(1e-9));
    }
    // One that turns smoothly gives a notch in small parts.
    var view = start;
    for (var i = 0; i < 5; i++) {
      view = turned(view, const Offset(0, -10), _at, isMouse: true);
    }
    expect(view.zoom, closeTo(1.2, 1e-9));
  });

  test('shift and the wheel of a mouse go sideways, also if the system did that', () {
    for (final by in const [Offset(0, 100), Offset(100, 0)]) {
      expect(turned(start, by, _at, isMouse: true, isShift: true), (at: const Offset(-100, 0), zoom: 1));
    }
  });

  test('two fingers on a touchpad move the board', () {
    expect(turned(start, const Offset(3, 12), _at, isMouse: false), (at: const Offset(-3, -12), zoom: 1));
    expect(turned(start, const Offset(0, 120), _at, isMouse: false), (at: const Offset(0, -120), zoom: 1));
  });

  test('with Ctrl, a touchpad zooms smoothly', () {
    final view = turned(start, const Offset(0, -10), _at, isMouse: false, isCtrl: true);
    expect(view.zoom, inExclusiveRange(1.05, 1.15));
    expect((toBoard(view, _at) - _at).distance, lessThan(1e-9));
  });

  test('cards are simple only below half of the real size', () {
    expect([0.1, 0.49, 0.5, 1.0, 2.0].map((zoom) => isSimple((at: Offset.zero, zoom: zoom))), [true, true, false, false, false]);
  });
}
