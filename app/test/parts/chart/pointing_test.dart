// Every ready-made part, with a real pointer on it. What the box says is compared with answers
// that are worked out by hand.

import 'package:cakrawala_app/parts/button.dart';
import 'package:cakrawala_app/parts/chart/answering.dart';
import 'package:cakrawala_app/parts/chart/figure.dart' show Said, saidIn;
import 'package:cakrawala_app/parts/chart/figure_view.dart';
import 'package:cakrawala_app/parts/chart/large_view.dart';
import 'package:cakrawala_app/parts/chart/legend_view.dart';
import 'package:cakrawala_app/parts/chart/pieces.dart';
import 'package:cakrawala_app/parts/chart/pointing.dart';
import 'package:cakrawala_app/parts/chart/tip.dart';
import 'package:flutter/gestures.dart';
import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';
import 'package:flutter_test/flutter_test.dart';

import '../../see.dart';
import 'cards.dart';

/// All words below it, one after the other.
String wordsOf(WidgetTester tester, Finder below) => tester.widgetList<RichText>(find.descendant(of: below, matching: find.byType(RichText), matchRoot: true, skipOffstage: false))
    .map((one) => one.text.toPlainText(includeSemanticsLabels: false, includePlaceholders: false).replaceAll('\u200b', '')).join();

/// What the real core says that the rows of these points have besides, one after the other.
const _hostile = '<img src="x" onerror="window.isHtml = 1"><from-project>bold</from-project>';
const _rows = {
  'What else a point has': [[('drink', _hostile)], [('drink', 'Coffee')]],
  'Real against predicted': [[('shop', _hostile)]],
  'Residuals': [[('cups', '30'), ('shop', 'Harbour')]],
  'Tuning runs': [[('depth', '4'), ('note', 'plain')], [('depth', '6'), ('note', _hostile)]],
  'Every point': [[('day', '2 January 2026')], [('day', '2 January 2026')]],
  'Q-Q plot': [[('day', '3 January 2026'), ('drink', _hostile)]],
};

Finder ofType(String name) => find.byWidgetPredicate((one) => one.runtimeType.toString() == name);
final chart = find.byType(Answering), tip = find.byType(Tip), now = ofType('_NowLine');
final legends = find.byWidgetPredicate((one) => one is LegendView || one is AmountsView || one is QuietLoud || one is LowHigh || one is KeyLine);

/// Shows the card in the middle of a window.
Future<void> showCard(WidgetTester tester, PartCard card) async {
  await show(tester, Center(child: SingleChildScrollView(child: card)), size: const Size(1000, 900));
  await images(tester);
}

/// A mouse that is far away at first.
Future<TestGesture> mouseIn(WidgetTester tester) async {
  final mouse = await tester.createGesture(kind: PointerDeviceKind.mouse);
  await mouse.addPointer(location: const Offset(5, 5));
  addTearDown(mouse.removePointer);
  return mouse;
}

/// What it says after two frames: one to find it, and one to show it.
Future<void> settle(WidgetTester tester) async {
  await tester.pump();
  await tester.pump();
}

Offset on(Rect box, double across, double down) => Offset(box.left + box.width * across, box.top + box.height * down);

void focusOn(WidgetTester tester, Finder part) =>
    tester.widgetList<Focus>(find.descendant(of: part, matching: find.byType(Focus))).firstWhere((one) => one.focusNode != null && one.onKeyEvent != null).focusNode!.requestFocus();

void main() {
  for (final example in examples.take(79)) {
    final Example(:title, :about, now: values, :legend, :says, :table, :points) = example;
    testWidgets('$title says what is under the pointer', (tester) async {
      final others = _rows[title];
      var asked = 0;
      await showCard(tester, PartCard(example, ask: others == null ? null : (row, signal) async => [for (final (name, value) in others[asked++]) Said({'name': name, 'value': value})]));
      // The sign for more or less is drawn.
      if (says != null) expect(wordsOf(tester, find.byType(LargeView)), says.replaceAll(RegExp('[▲▼]'), ''));
      if (about != null) expect(wordsOf(tester, find.byType(SoftLine).first), about);
      if (legend != null) expect(wordsOf(tester, legends.first), legend);
      if (values != null) expect(wordsOf(tester, now), values);
      if (table != null) {
        final cells = tester.widget<Table>(find.byType(Table)).children.map((row) => row.children.map((cell) => wordsOf(tester, find.byWidget(cell))).join('|')).join('\n');
        expect(cells, table);
      }
      if (points.isEmpty) return;
      final part = chart.evaluate().isEmpty ? find.byType(Pointing) : chart;
      final box = tester.getRect(part), mouse = await mouseIn(tester);
      for (final (:across, :down, :told) in points) {
        await mouse.moveTo(on(box, across, down));
        await settle(tester);
        if (others != null) await tester.pump(const Duration(milliseconds: 300));
        await tester.pump();
        expect(tip, findsOneWidget, reason: 'nothing where it should say $told');
        expect(wordsOf(tester, tip), told);
      }
      // Without a pointer, it is only a picture again.
      await mouse.moveTo(const Offset(5, 5));
      await settle(tester);
      expect(tip, findsNothing);
      // The same words with the keyboard, also for a screen reader.
      focusOn(tester, part);
      await tester.pump();
      await tester.sendKeyEvent(LogicalKeyboardKey.arrowRight);
      await settle(tester);
      expect(tip, findsOneWidget);
      final heard = tester.widgetList<Semantics>(find.descendant(of: part, matching: find.byType(Semantics))).map((one) => one.properties);
      final said = heard.any((one) => one.slider == true) ? heard.firstWhere((one) => one.slider == true).value : heard.firstWhere((one) => one.liveRegion == true).label;
      expect(said, saidOf(tester.widget<Tip>(tip).told));
      expect(said, isNotEmpty);
    });
  }

  testWidgets('no words of a chart cover each other or stick out', (tester) async {
    final wrong = <String>[];
    for (final example in examples.take(79)) {
      await showCard(tester, PartCard(example, key: ValueKey(example.title)));
      for (final one in chart.evaluate()) {
        final wide = one.size!.width, all = <(String, Rect)>[];
        void read(List<Piece> pieces, Offset at) {
          for (final piece in pieces) {
            if (piece is GroupPiece) read(piece.pieces, at + piece.at);
            if (piece is! WordsPiece) continue;
            final painter = TextPainter(text: TextSpan(text: piece.words, style: piece.style), textDirection: TextDirection.ltr)..layout();
            final left = piece.x - switch (piece.anchor) { 'middle' => painter.width / 2, 'end' => painter.width, _ => 0 };
            all.add((piece.words, Rect.fromLTWH(left, piece.y - 12, painter.width, 16).shift(at)));
            painter.dispose();
          }
        }

        for (final paint in tester.widgetList<CustomPaint>(find.descendant(of: find.byWidget(one.widget), matching: find.byType(CustomPaint)))) {
          if (paint.painter case final Pieced painter) read(painter.pieces, Offset.zero);
        }
        for (final (i, (words, box)) in all.indexed) {
          if (box.left < -2 || box.right > wide + 2) wrong.add('${example.title}: $words sticks out');
          for (final (other, place) in all.skip(i + 1)) {
            final shared = box.intersect(place);
            // The boxes are higher than the letters.
            if (shared.width > 1 && shared.height > 8) wrong.add('${example.title}: $words and $other');
          }
        }
      }
    }
    expect(wrong, isEmpty);
  });

  testWidgets('only a pointer that rests asks for the row of a point', (tester) async {
    var asked = 0;
    await showCard(tester, PartCard(exampleOf('What else a point has'), ask: (row, signal) async {
      asked += 1;
      return saidIn([{'name': 'drink', 'value': 'Coffee'}]);
    }));
    final box = tester.getRect(chart), mouse = await mouseIn(tester);
    for (var i = 0; i <= 40; i++) {
      await mouse.moveTo(on(box, i / 40, 0.7 - i / 80));
      await tester.pump(const Duration(milliseconds: 16));
    }
    await mouse.moveTo(const Offset(5, 5));
    await tester.pump(const Duration(milliseconds: 500));
    expect(asked, 0);
    await mouse.moveTo(on(box, 0.44, 0.2));
    await settle(tester);
    final before = wordsOf(tester, tip);
    await tester.pump(const Duration(milliseconds: 300));
    await settle(tester);
    expect((asked, wordsOf(tester, tip)), (1, '${before}drinkCoffee'));
  });

  testWidgets('a drag looks closer, and a press keeps a box open', (tester) async {
    await showCard(tester, PartCard(exampleOf('Points with a trend')));
    final box = tester.getRect(chart), mouse = await mouseIn(tester), before = wordsOf(tester, now), high = tester.getSize(find.byType(PartCard)).height;
    await mouse.moveTo(on(box, 0.4, 0.5));
    await mouse.down(on(box, 0.4, 0.5));
    await mouse.moveTo(on(box, 0.6, 0.4));
    await settle(tester);
    expect(tip, findsNothing);
    // Also if the button comes up beside the chart.
    await mouse.moveTo(Offset(box.right + 30, box.center.dy));
    await mouse.up();
    await settle(tester);
    expect(wordsOf(tester, now), matches(RegExp(r'^\d of 10 pointsShow all$')));
    expect(tester.getSize(find.byType(PartCard)).height, high);
    await tester.tap(find.text('Show all'));
    await settle(tester);
    expect(wordsOf(tester, now), before);

    // The place of the one with 8 minutes.
    await mouse.moveTo(on(box, 0.86, 0.32));
    await settle(tester);
    await mouse.down(on(box, 0.86, 0.32));
    await mouse.up();
    await settle(tester);
    expect(tester.widget<Tip>(tip).onClose, isNotNull);
    final said = wordsOf(tester, tip);
    await mouse.moveTo(on(box, 0.2, 0.8));
    await settle(tester);
    expect(wordsOf(tester, tip), said);
    await mouse.moveTo(const Offset(5, 5));
    await settle(tester);
    await tester.tap(find.byType(SignButton));
    await settle(tester);
    expect(tip, findsNothing);

    // The same with the keyboard.
    focusOn(tester, chart);
    await tester.pump();
    for (var i = 0; i < 3; i++) {
      await tester.sendKeyEvent(LogicalKeyboardKey.arrowRight);
    }
    await tester.sendKeyEvent(LogicalKeyboardKey.equal, character: '+');
    await settle(tester);
    expect(wordsOf(tester, now), contains('of 10 points'));
    await tester.sendKeyEvent(LogicalKeyboardKey.minus, character: '-');
    await settle(tester);
    expect(wordsOf(tester, now), before);
    await tester.sendKeyEvent(LogicalKeyboardKey.arrowRight);
    await tester.sendKeyEvent(LogicalKeyboardKey.enter);
    await settle(tester);
    expect(tester.widget<Tip>(tip).onClose, isNotNull);
    await tester.sendKeyEvent(LogicalKeyboardKey.escape);
    await settle(tester);
    expect(tip, findsNothing);
  });

  testWidgets('no word of a name breaks because its value is long', (tester) async {
    await showCard(tester, PartCard(exampleOf('Line with an event')));
    final mouse = await mouseIn(tester);
    await mouse.moveTo(on(tester.getRect(chart), 0.5, 0.5));
    await settle(tester);
    expect(tester.getSize(find.descendant(of: tip, matching: find.textContaining('Event', findRichText: true)).last).height, lessThan(24));
  });

  testWidgets('a double press shows all again', (tester) async {
    await showCard(tester, PartCard(exampleOf('Points with a trend')));
    final box = tester.getRect(chart), mouse = await mouseIn(tester), before = wordsOf(tester, now);
    await mouse.moveTo(on(box, 0.4, 0.5));
    await mouse.down(on(box, 0.4, 0.5));
    await mouse.moveTo(on(box, 0.6, 0.4));
    await mouse.up();
    await settle(tester);
    expect(wordsOf(tester, now), isNot(before));
    for (var i = 0; i < 2; i++) {
      await mouse.down(on(box, 0.5, 0.5));
      await mouse.up();
      await tester.pump(const Duration(milliseconds: 60));
    }
    await settle(tester);
    expect(wordsOf(tester, now), before);
  });

  testWidgets('on the canvas, a drag is not for the chart, and only a press keeps a box', (tester) async {
    await showCard(tester, PartCard(exampleOf('Points with a trend'), isSmall: true));
    final box = tester.getRect(chart), mouse = await mouseIn(tester);
    expect(now, findsNothing);
    await mouse.moveTo(on(box, 0.4, 0.5));
    await mouse.down(on(box, 0.4, 0.5));
    await mouse.moveTo(on(box, 0.6, 0.4));
    await mouse.up();
    await settle(tester);
    expect(tester.widgetList<Tip>(tip).where((one) => one.onClose != null), isEmpty);
  });

  testWidgets('a name of the legend leaves its marks out and brings them back', (tester) async {
    await showCard(tester, PartCard(exampleOf('Stacked')));
    final name = find.descendant(of: legends, matching: find.textContaining('Coffee', findRichText: true));
    final before = wordsOf(tester, now);
    await tester.tap(name);
    await settle(tester);
    expect(tester.widget<Opacity>(find.ancestor(of: name, matching: find.byType(Opacity)).first).opacity, 0.45);
    expect(wordsOf(tester, now), isNot(before));
    await tester.tap(name);
    await settle(tester);
    expect(wordsOf(tester, now), before);
  });

  testWidgets('a long name in a legend begins on the left and has its own room', (tester) async {
    await showCard(tester, PartCard(exampleOf('Stacked')));
    final signs = tester.widgetList<Swatch>(find.descendant(of: legends, matching: find.byType(Swatch))).map((one) => tester.getRect(find.byWidget(one)).left).toList();
    expect(signs, hasLength(2));
    expect(signs[0], signs[1]);
    expect(tester.getRect(legends).bottom, lessThanOrEqualTo(tester.getRect(chart).top));
  });

  testWidgets('an image that was broken shows after it was repaired', (tester) async {
    var isBroken = true;
    final example = exampleOf('Images beside each other');
    PartCard card(String what) => PartCard(example, images: (what: what, load: (of, file, signal) async {
      final bytes = await imageAt(of, file, signal);
      return isBroken && file == 'more/cake.png' ? Uint8List.sublistView(bytes, 0, 20) : bytes;
    }));
    await showCard(tester, card('first'));
    expect(find.textContaining('This is no image', findRichText: true), findsOneWidget);
    expect(find.byType(RawImage), findsOneWidget);
    isBroken = false;
    await showCard(tester, card('again'));
    expect(find.textContaining('This is no image', findRichText: true), findsNothing);
    expect(find.byType(RawImage), findsNWidgets(2));
  });

  testWidgets('far away, the picture stays where it is without what one cannot read', (tester) async {
    await showCard(tester, PartCard(exampleOf('Stacked')));
    final before = tester.getRect(chart);
    await showCard(tester, PartCard(exampleOf('Stacked'), isFar: true));
    expect(tester.getRect(chart), before);
  });
}
