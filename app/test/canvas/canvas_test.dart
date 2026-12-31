// The canvas in a window, with a mouse and a keyboard.

import 'dart:ui' show PointerDeviceKind, Tristate;

import 'package:cakrawala_app/canvas/cards.dart' show endsOf;
import 'package:cakrawala_app/canvas/grid.dart';
import 'package:cakrawala_app/canvas/room.dart';
import 'package:cakrawala_app/canvas/view.dart';
import 'package:cakrawala_app/canvas/world.dart';
import 'package:flutter/foundation.dart';
import 'package:flutter/gestures.dart' show kMiddleMouseButton;
import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart' hide Canvas, Flow, View;
import 'package:flutter_test/flutter_test.dart';

import '../see.dart';
import 'bed.dart';
import 'made_up.dart';

/// Each card shows its settings.
Flow opened(Flow flow) {
  final cards = [for (final card in flow.cards) card.copy(isOpen: card.knobs.isNotEmpty)];
  return (cards: cards, wires: flow.wires, places: roomFor(cards, flow.places));
}

/// The pointer, the card that it holds, and where that was.
typedef Grabbed = ({TestGesture hand, String name, Offset home, Offset from});

extension on WidgetTester {
  Future<Grabbed> grabFirst() async {
    final name = scene.cards.first.name, from = gripOf(name);
    return (hand: await grab(from), name: name, home: placeOf(name), from: from);
  }

  Future<void> goTo(TestGesture hand, Offset at) async {
    await hand.moveTo(at);
    await pump();
  }

  /// How far the ends of the wires are from the connection points of their cards.
  double get loosest {
    var most = 0.0;
    for (final (wire, way) in [...scene.heldWays, for (final MapEntry(:key, :value) in scene.ways.entries) if (!scene.moves(key)) (key, value)]) {
      final (start, end) = endsOf(wire, scene.byName, scene.placeOf)!;
      for (final (one, other) in [(way.points.first.at, start), (way.points.last.at, end)]) {
        final far = (one - other).distance;
        if (far > most) most = far;
      }
    }
    return most;
  }
}

void main() {
  testWidgets('a card lands where it was let go, however quick that was', (tester) async {
    await tester.open(Bed(flow: madeUp(6)));
    final (:hand, :name, :home, :from) = await tester.grabFirst();
    // All in one go, so that nothing is drawn in between.
    await hand.moveTo(from - const Offset(100, 0));
    await hand.moveTo(from - const Offset(300, 0));
    await hand.moveTo(from - const Offset(400, 0));
    await hand.up();
    await tester.pump();
    expect(tester.placeOf(name).dx, ((home.dx - 400 / tester.seen.zoom) / 20).round() * 20);
  });

  testWidgets('a second finger does not move the card that the first one holds', (tester) async {
    await tester.open(Bed(flow: madeUp(6)));
    final name = tester.scene.cards.first.name, home = tester.placeOf(name), from = tester.gripOf(name);
    final one = await tester.startGesture(from), other = await tester.startGesture(from + const Offset(5, 0));
    await one.moveTo(from - const Offset(200, 0));
    await other.moveTo(from + const Offset(300, 0));
    await other.up();
    await one.moveTo(from - const Offset(400, 0));
    await one.up();
    await tester.pump();
    expect(tester.placeOf(name).dx, ((home.dx - 400 / tester.seen.zoom) / 20).round() * 20);
  });

  testWidgets('a dragged card shows where it lands, and lands there', (tester) async {
    await tester.open(Bed(flow: madeUp(6)));
    final (:hand, :name, :home, :from) = await tester.grabFirst();
    await tester.goTo(hand, from + const Offset(30, -60));
    await tester.goTo(hand, from + const Offset(33, -68));
    final during = tester.seen;
    expect(tester.scene.drag?.landing.topLeft, home + const Offset(40, -60));
    expect(tester.placeOf(name).dx, home.dx + 33);
    expect(tester.loosest, lessThan(1), reason: 'a wire left its connection point');
    await hand.up();
    await tester.pump();
    expect(tester.placeOf(name), home + const Offset(40, -60));
    expect((tester.scene.drag, tester.bed.chosen), (null, null), reason: 'a drag is not a click');
    expect(tester.seen, during, reason: 'the board stays where it is after a drag');
    expect(tester.loosest, lessThan(1));
  });

  testWidgets('a card dropped on another goes next to it', (tester) async {
    await tester.open(Bed(flow: madeUp(6)));
    final (:hand, :name, :home, from: _) = await tester.grabFirst();
    final other = tester.scene.cards[1].name, to = tester.gripOf(other);
    await tester.goTo(hand, to - const Offset(5, 0));
    await tester.goTo(hand, to);
    await hand.up();
    await tester.pump();
    final one = tester.placeOf(name) & tester.scene.byName[name]!.size, next = tester.placeOf(other) & tester.scene.byName[other]!.size;
    expect(one.topLeft, isNot(home));
    expect(one.inflate(square - 1).overlaps(next), false);
    expect((one.left % 20, one.top % 20), (0, 0));
  });

  testWidgets('Escape ends a drag and changes nothing', (tester) async {
    await tester.open(Bed(flow: madeUp(6)));
    final (:hand, :name, :home, :from) = await tester.grabFirst();
    await tester.goTo(hand, from + const Offset(100, 100));
    expect(tester.scene.drag, isNotNull);
    await tester.key(LogicalKeyboardKey.escape);
    expect(tester.scene.drag, null);
    await tester.goTo(hand, from + const Offset(200, 100));
    await hand.up();
    await tester.pump();
    expect(tester.placeOf(name), home);
  });

  testWidgets('a card held at the edge moves the board along', (tester) async {
    await tester.open(Bed(flow: madeUp(6)));
    final before = tester.seen, right = tester.getTopRight(find.byType(Bed)).dx;
    final (:hand, :name, :home, :from) = await tester.grabFirst();
    await tester.goTo(hand, Offset(right - 60, 400));
    await tester.goTo(hand, Offset(right - 20, 400));
    for (var i = 0; i < 25; i++) {
      await tester.pump(const Duration(milliseconds: 20));
    }
    final far = before.at.dx - tester.seen.at.dx;
    // 700 pixels in a second, however many frames the screen shows.
    expect(far, inInclusiveRange(300, 360));
    await hand.up();
    await tester.pump();
    final now = tester.placeOf(name);
    expect(now.dx - home.dx, greaterThan(right - 20 - from.dx + 60), reason: 'the card did not go along');
    expect((now.dx % 20, now.dy % 20), (0, 0));
    await tester.pump(const Duration(seconds: 1));
    expect(before.at.dx - tester.seen.at.dx, closeTo(far, 15), reason: 'the board went on by itself');
  });

  testWidgets('a card that is at the edge already does not move the board', (tester) async {
    await tester.open(Bed(flow: madeUp(6)));
    final name = tester.scene.cards.first.name, at = tester.gripOf(name);
    await tester.wheel(at, Offset(at.dx - tester.corner.dx - 30, 1), kind: PointerDeviceKind.trackpad);
    final before = tester.seen, edge = tester.gripOf(name);
    expect(edge.dx - tester.corner.dx, lessThan(40));
    final hand = await tester.grab(edge);
    await tester.goTo(hand, edge + const Offset(5, 30));
    await tester.pump(const Duration(milliseconds: 200));
    expect(tester.seen, before);
    await hand.up();
  });

  testWidgets('a click chooses a card, and the empty board moves', (tester) async {
    await tester.open(Bed(flow: madeUp(6)));
    final before = tester.seen, places = tester.bed.places, name = tester.scene.cards[1].name;
    await tester.click(tester.gripOf(name));
    expect(tester.bed.chosen, name);
    // The ring is for the keyboard, and the card has the focus all the same.
    WorldPainter painter() => tester.widgetList<CustomPaint>(find.byType(CustomPaint)).map((one) => one.painter).whereType<WorldPainter>().first;
    expect((tester.focused, painter().world.focused), (name, null));
    await tester.key(LogicalKeyboardKey.shiftLeft);
    expect(painter().world.focused, name);
    final hand = await tester.grab(tester.corner + const Offset(30, 30));
    await tester.goTo(hand, tester.corner + const Offset(80, 50));
    await tester.goTo(hand, tester.corner + const Offset(130, 70));
    await hand.up();
    expect(tester.seen.at - before.at, const Offset(100, 40));
    // The middle button moves the board from anywhere.
    final on = tester.gripOf(name), middle = await tester.grab(on, buttons: kMiddleMouseButton);
    await tester.goTo(middle, on - const Offset(50, 40));
    await middle.up();
    expect(tester.seen.at - before.at, const Offset(50, 0));
    expect(tester.bed.places, places);
  });

  testWidgets('a click beside the cards and Escape leave the card that was chosen', (tester) async {
    await tester.open(Bed(flow: madeUp(6)));
    final name = tester.scene.cards[1].name, empty = tester.corner + const Offset(30, 30);
    await tester.click(tester.gripOf(name));
    // Moving the board is no click.
    final hand = await tester.grab(empty);
    await tester.goTo(hand, empty + const Offset(50, 20));
    await hand.up();
    expect(tester.bed.chosen, name);
    await tester.click(empty);
    expect(tester.bed.chosen, null);
    await tester.click(tester.gripOf(name));
    expect(tester.bed.chosen, name);
    await tester.key(LogicalKeyboardKey.escape);
    expect((tester.bed.chosen, tester.focused), (null, name), reason: 'the keyboard goes on from there');
    final painter = tester.widgetList<CustomPaint>(find.byType(CustomPaint)).map((one) => one.painter).whereType<WorldPainter>().first;
    expect(painter.world.focused, null, reason: 'with a ring, it would look chosen');
  });

  testWidgets('with Space, a drag moves the board from a card, and Space alone chooses it', (tester) async {
    await tester.open(Bed(flow: madeUp(6)));
    final name = tester.scene.cards.first.name, before = tester.seen, home = tester.placeOf(name);
    await tester.key(LogicalKeyboardKey.tab);
    await tester.key(LogicalKeyboardKey.tab);
    await tester.sendKeyDownEvent(LogicalKeyboardKey.space);
    final hand = await tester.grab(tester.gripOf(name));
    await hand.moveBy(const Offset(60, 20));
    await hand.up();
    await tester.sendKeyUpEvent(LogicalKeyboardKey.space);
    await tester.pump();
    expect((tester.seen.at - before.at, tester.placeOf(name), tester.bed.chosen), (const Offset(60, 20), home, null));
    await tester.click(tester.gripOf(name));
    tester.bed.choose(null);
    await tester.key(LogicalKeyboardKey.space);
    expect(tester.bed.chosen, name);
  });

  testWidgets('the wheel zooms at the pointer, two fingers move, pinching zooms', (tester) async {
    await tester.open(Bed(flow: madeUp(20)));
    final before = tester.seen, name = tester.scene.cards[7].name, at = tester.gripOf(name);
    final on = toBoard(before, at - tester.corner);
    Matcher isStill() => within(distance: 1, from: at);
    await tester.wheel(at, const Offset(0, -120));
    final larger = tester.seen;
    expect(larger.zoom, greaterThan(before.zoom * 1.15), reason: 'the wheel did not zoom');
    expect(tester.inWindow(on), isStill());
    await tester.wheel(at, const Offset(7, 21), kind: PointerDeviceKind.trackpad);
    expect(tester.seen.at - larger.at, const Offset(-7, -21));
    await tester.wheel(at, const Offset(-7, -21), kind: PointerDeviceKind.trackpad);
    await tester.sendKeyDownEvent(LogicalKeyboardKey.controlLeft);
    await tester.wheel(at, const Offset(0, 9));
    await tester.sendKeyUpEvent(LogicalKeyboardKey.controlLeft);
    expect(tester.seen.zoom, lessThan(larger.zoom), reason: 'pinching did not zoom');
    expect(tester.inWindow(on), isStill());
    // A touchpad that tells of both fingers.
    final pad = await tester.createGesture(kind: PointerDeviceKind.trackpad), then = tester.seen;
    await pad.panZoomStart(at);
    await pad.panZoomUpdate(at, pan: const Offset(10, 5));
    expect(tester.seen.at - then.at, within(distance: 0.01, from: const Offset(10, 5)));
    await pad.panZoomUpdate(at, pan: const Offset(10, 5), scale: 1.5);
    await pad.panZoomEnd();
    expect(tester.seen.zoom, closeTo(then.zoom * 1.5, 0.001));
    await tester.pump(const Duration(seconds: 1));
  });

  testWidgets('everything also works with the keyboard', (tester) async {
    await tester.open(Bed(flow: madeUp(40)));
    final before = tester.seen;
    await tester.key(LogicalKeyboardKey.tab);
    expect(tester.focused, 'board');
    await tester.key(LogicalKeyboardKey.arrowRight);
    expect(tester.seen.at.dx, before.at.dx - 60);
    for (var i = 0; i < 5; i++) {
      await tester.key(LogicalKeyboardKey.equal);
    }
    expect(tester.seen.zoom, greaterThan(before.zoom * 2));
    await tester.key(LogicalKeyboardKey.digit0);
    expect(tester.seen.zoom, closeTo(1, 1e-9));
    // Through all cards: each gets the focus and can be seen.
    final window = tester.getRect(find.byType(Bed));
    for (final card in tester.scene.cards) {
      await tester.key(LogicalKeyboardKey.tab);
      expect(tester.focused, card.name);
      final box = tester.boxOf(card.name);
      expect(window.expandToInclude(box), window, reason: '${card.name} is outside');
    }
    final last = tester.scene.cards.last.name, home = tester.placeOf(last);
    await tester.key(LogicalKeyboardKey.enter);
    expect(tester.bed.chosen, last);
    await tester.key(LogicalKeyboardKey.arrowDown);
    await tester.key(LogicalKeyboardKey.arrowRight, isShift: true);
    expect(tester.placeOf(last) - home, const Offset(100, 20));
    await tester.key(LogicalKeyboardKey.keyF);
    expect(tester.seen.zoom, lessThan(1));
    // The buttons come after the cards.
    await tester.key(LogicalKeyboardKey.tab);
    await tester.key(LogicalKeyboardKey.enter);
    expect(tester.placeOf(last), home, reason: 'this was not Tidy up');
    await tester.pump(const Duration(seconds: 1));
  });

  testWidgets('below half of the real size a card shows only its name and grade, and nothing jumps', (tester) async {
    await tester.open(Bed(flow: opened(madeUp(6, hasKnobs: true))));
    final middle = tester.getCenter(find.byType(Bed));
    Future<void> zoomTo(double to) async {
      tester.scene.look(zoomed(tester.seen, to / tester.seen.zoom, middle - tester.corner));
      await tester.pump(const Duration(milliseconds: 200));
      await tester.pump();
    }

    await zoomTo(0.6);
    final boxes = {...tester.scene.boxes}, ways = tester.scene.ways.values.toList();
    expect(tester.scene.isFar, false);
    await zoomTo(0.45);
    expect((tester.scene.isFar, mapEquals(tester.scene.boxes, boxes), listEquals(tester.scene.ways.values.toList(), ways)), (true, true, true));
  });

  testWidgets('a card that is gone gives the keyboard to the board', (tester) async {
    final flow = madeUp(6);
    await tester.open(Bed(flow: flow));
    final name = flow.cards[1].name;
    await tester.click(tester.gripOf(name));
    expect(tester.focused, name);
    await tester.open(Bed(flow: (cards: [for (final card in flow.cards) if (card.name != name) card], wires: const [], places: flow.places)));
    await tester.pump();
    expect(tester.focused, 'board');
  });

  testWidgets('a card keeps the keyboard when the canvas goes to another place of the app', (tester) async {
    final flow = madeUp(6), key = GlobalKey();
    await show(tester, Bed(key: key, flow: flow));
    final name = flow.cards[1].name;
    await tester.click(tester.gripOf(name));
    expect(tester.focused, name);
    await show(tester, Padding(padding: const EdgeInsets.all(1), child: Bed(key: key, flow: flow)));
    await tester.pump();
    expect(tester.focused, name);
    await tester.key(LogicalKeyboardKey.arrowDown);
    expect(tester.placeOf(name), flow.places[name]! + const Offset(0, 20));
  });

  testWidgets('a card nobody can move moves the view instead', (tester) async {
    await tester.open(Bed(flow: madeUp(6), isFixed: true));
    final before = tester.seen;
    final (:hand, :name, :home, :from) = await tester.grabFirst();
    await tester.goTo(hand, from + const Offset(50, 30));
    await hand.up();
    expect((tester.placeOf(name), tester.seen.at - before.at), (home, const Offset(50, 30)));
    expect(find.text('Tidy up'), findsNothing);
  });

  testWidgets('a screen reader hears of the cards again only if something about them changed', (tester) async {
    await tester.open(Bed(flow: madeUp(6)));
    CustomPainter said() => tester.widget<CustomPaint>(find.byWidgetPredicate((one) => one is CustomPaint && '${one.painter.runtimeType}' == '_SaidPainter')).painter!;
    // The first time, the card also gets the keyboard, and that is something to hear.
    await (await tester.grabFirst()).hand.up();
    await tester.pump();
    final before = said();
    final (:hand, :from, name: _, home: _) = await tester.grabFirst();
    await tester.goTo(hand, from + const Offset(0, 90));
    final held = said();
    expect((identical(held, before), held.shouldRebuildSemantics(before)), (false, false), reason: 'it is still where it was');
    await hand.up();
    await tester.pump();
    expect(said().shouldRebuildSemantics(held), isTrue);
  });

  testWidgets('a screen reader hears every card, and can choose it', (tester) async {
    final flow = madeUp(6), said = tester.ensureSemantics();
    await tester.open(Bed(flow: flow));
    for (final card in flow.cards) {
      final node = find.semantics.byPredicate((node) => node.label.startsWith(card.name) || node.label.contains(', ${card.name}'));
      expect(node, findsOne);
      expect(node.evaluate().single.getSemanticsData().flagsCollection.isButton, true);
    }
    final second = flow.cards[1].name, node = find.semantics.byPredicate((node) => node.label.contains(second));
    tester.semantics.tap(node);
    await tester.pump();
    expect(tester.bed.chosen, second);
    expect(node.evaluate().single.getSemanticsData().flagsCollection.isToggled, Tristate.isTrue);
    await tester.key(LogicalKeyboardKey.tab);
    await tester.key(LogicalKeyboardKey.tab);
    await tester.key(LogicalKeyboardKey.arrowDown);
    expect(find.semantics.byPredicate((node) => RegExp(r'^\S+ moved to column -?\d+, row -?\d+$').hasMatch(node.label)), findsOne);
    said.dispose();
  });
}
