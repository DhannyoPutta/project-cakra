// A sound and a heart on the stage. The core is made up.

import 'dart:convert';
import 'dart:math';
import 'dart:typed_data';
import 'dart:ui' show PictureRecorder;

import 'package:cakrawala_app/closer/strip/clock.dart';
import 'package:cakrawala_app/closer/strip/paints.dart';
import 'package:cakrawala_app/closer/strip/strip_lens.dart';
import 'package:cakrawala_app/closer/strip/strip_view.dart';
import 'package:cakrawala_app/closer/strip/told.dart';
import 'package:cakrawala_app/core/door.dart';
import 'package:flutter/gestures.dart' show PointerDeviceKind, PointerScrollEvent;
import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';
import 'package:flutter_test/flutter_test.dart';

import '../see.dart';
import '../whole.dart';
import 'closer_test.dart' show pictured, withPhotos;
import 'signals.dart';

/// Looks at a result that is one file with this in it.
Future<(OneBoard, StripLens)> looking(WidgetTester tester, Signals signals, {String theme = 'dark'}) async {
  final board = OneBoard(tester)..core.answer = (path, body) => switch (path.split('/').last) {
    'things' => {'names': ['night-01.wav'], 'bytes': [100], 'left_out': 0, 'is_alone': true},
    'told' => const <Object>[],
    'thing' when body == null => signals.about,
    'thing' => signals.answer(body as Json),
    _ => null,
  };
  await board.open(withPhotos(), const Size(1440, 900), theme);
  await tester.clickCard('sales');
  await tester.hitWords('Look closer');
  await pictured(tester);
  return (board, tester.widget<StripView>(find.byType(StripView)).lens);
}

Offset _spot(WidgetTester tester, double share, [double down = 0.3]) {
  final box = tester.getRect(find.byType(StripView));
  return Offset(box.left + 104 + (box.width - 116) * share, box.top + box.height * down);
}

void main() {
  testWidgets('a wave fills all between its lowest and its highest values, and a curve joins its dots', (tester) async {
    const wide = 40, high = 20, blue = Color(0xff3987e5);
    final window = StripWindow({'from': 0, 'to': 40, 'places': 40, 'channels': const <Object>[]});
    Future<Uint32List> painted(Drawn drawn) async {
      final recorder = PictureRecorder();
      paintWave(Canvas(recorder), const Lane(Rect.fromLTWH(0, 0, 40, 20), -1, 1), drawn, window, (from: 0, to: 40), blue);
      final image = recorder.endRecording().toImageSync(wide, high);
      return (await tester.runAsync(() async => (await image.toByteData())!.buffer.asUint32List()))!;
    }

    final full = await painted(Drawn.of(Float32List(40)..fillRange(0, 40, -1), Float32List(40)..fillRange(0, 40, 1)));
    expect(full.toSet(), hasLength(1), reason: 'each dot has the same colour');
    expect(full.first, isNot(0));
    final low = await painted(Drawn.of(Float32List(40)..fillRange(0, 40, -1), Float32List(40)));
    expect([low[9 * wide + 20], low[10 * wide + 20], low[19 * wide + 20]], [0, full.first, full.first]);
    final values = Float32List.fromList([for (var i = 0; i < 40; i++) 0]);
    final curve = await painted(Drawn({'channel': 0, 'runs': [{'at': 0.5, 'every': 1, 'values': base64Encode(values.buffer.asUint8List())}]}));
    for (var x = 2; x < 38; x++) {
      expect(curve[9 * wide + x] | curve[10 * wide + x], isNot(0), reason: 'at $x');
      expect(curve[3 * wide + x], 0);
    }
  });

  for (final theme in ['dark', 'light']) {
    testWidgets('a night of sound is seen from far away and up close ($theme)', (tester) async {
      final (board, lens) = await looking(tester, night(), theme: theme);
      await see(tester, 'sound-far-$theme');
      final words = allWords(tester);
      for (final said in ['10 min of sound', 'cough', 'phone', 'door', 'You see all of it', 'so no peak is lost', 'Orange edge']) {
        expect(words, contains(said));
      }
      lens.span.show(100, 160);
      await pictured(tester);
      await see(tester, 'sound-middle-$theme');
      await tester.sendKeyEvent(LogicalKeyboardKey.keyN, character: 'n');
      await pictured(tester);
      expect(lens.chosen?.mark, isNotNull);
      final mark = lens.told.marks[lens.chosen!.mark!];
      lens.span.show(mark.at - 1, mark.at + 3);
      await pictured(tester);
      await see(tester, 'sound-picked-$theme');
      for (final said in ['begins', 'lasts', 'loudness', 'highest', 'Next mark']) {
        expect(allWords(tester), contains(said));
      }
      lens.span.show(mark.at, mark.at + 0.025);
      await pictured(tester);
      expect(allWords(tester), contains('Every single value.'));
      await see(tester, 'sound-near-$theme');
      await board.close();
    });

    testWidgets('a heart has a lane for each channel, and a gap stays empty ($theme)', (tester) async {
      final (board, lens) = await looking(tester, heart(), theme: theme);
      await see(tester, 'heart-far-$theme');
      expect(lens.lanes.length, 12);
      expect(allWords(tester), contains('Nothing was measured'));
      lens.span.show(4, 12);
      await pictured(tester);
      await tester.tapAt(_spot(tester, 0.3), kind: PointerDeviceKind.mouse);
      await pictured(tester);
      expect(allWords(tester), contains('Values there'));
      expect(allWords(tester), contains('19 December 2026, 23:15:06'));
      await see(tester, 'heart-near-$theme');
      lens.show([1, 7]);
      await pictured(tester);
      await see(tester, 'heart-two-$theme');
      await board.close();
    });
  }

  testWidgets('the wheel goes closer to what is under the pointer, and dragging moves', (tester) async {
    final (board, lens) = await looking(tester, night(minutes: 1));
    final span = lens.span;
    final at = _spot(tester, 0.75), place = span.placeOf(0.75, 1);
    await tester.sendEventToBinding(PointerScrollEvent(position: at, scrollDelta: const Offset(0, -400)));
    await pictured(tester);
    expect(span.long, closeTo(60 / e, 0.1));
    expect(span.placeOf(0.75, 1), closeTo(place, 0.2), reason: 'it stays under the pointer');
    final from = span.from, asked = lens.window!;
    expect(asked.from < span.from && asked.to > span.to, true, reason: 'a little more is there already');
    final hand = await tester.startGesture(at, kind: PointerDeviceKind.mouse);
    await hand.moveBy(const Offset(-73, 0));
    await hand.up();
    await pictured(tester);
    expect(span.from, greaterThan(from));
    expect(lens.chosen, isNull, reason: 'it was no click');
    for (final (key, isIt) in [
      (LogicalKeyboardKey.home, () => span.from == 0), (LogicalKeyboardKey.arrowRight, () => span.from > 0), (LogicalKeyboardKey.end, () => span.to == span.all),
    ]) {
      await tester.keyOf(key);
      expect(isIt(), true, reason: '$key');
    }
    await tester.sendKeyEvent(LogicalKeyboardKey.digit0, character: '0');
    expect(span.isAll, true);
    await tester.sendKeyEvent(LogicalKeyboardKey.equal, character: '+');
    expect(span.long, closeTo(40, 0.1));
    await board.close();
  });

  testWidgets('dragging with Shift picks a stretch, which stays picked', (tester) async {
    final (board, lens) = await looking(tester, heart(hasGap: false));
    await tester.sendKeyDownEvent(LogicalKeyboardKey.shiftLeft);
    final hand = await tester.startGesture(_spot(tester, 0.2, 0.13), kind: PointerDeviceKind.mouse);
    await hand.moveTo(_spot(tester, 0.1, 0.13));
    await tester.pump();
    expect(lens.chosen!.to - lens.chosen!.from, closeTo(6, 0.1));
    await hand.up();
    await tester.sendKeyUpEvent(LogicalKeyboardKey.shiftLeft);
    await pictured(tester);
    expect((lens.span.isAll, lens.chosen!.channel), (true, 1));
    expect(allWords(tester), contains('lowest'));
    for (final said in ['varies by', '± ', 'The other channels', 'II\n']) {
      expect(allWords(tester), contains(said));
    }
    await see(tester, 'heart-stretch');
    lens.span.show(30, 40);
    await pictured(tester);
    expect(allWords(tester), contains('It is not where you look now.'));
    await tester.hitWords('Show only this');
    expect(lens.span.long, closeTo(6, 0.1));
    // The same without a key, for whoever has only a mouse.
    await tester.hitWords('Select');
    await tester.dragFrom(_spot(tester, 0.5), const Offset(100, 0), kind: PointerDeviceKind.mouse);
    await pictured(tester);
    expect(lens.chosen!.to - lens.chosen!.from, lessThan(1));
    await board.close();
  });

  testWidgets('marks are found one after the other, and those of one kind by themselves', (tester) async {
    final (board, lens) = await looking(tester, night());
    Future<void> next(String letter) async {
      await tester.sendKeyEvent(LogicalKeyboardKey.keyN, character: letter);
      await pictured(tester);
    }

    await next('n');
    await next('n');
    await next('n');
    expect(lens.chosen!.mark, 2);
    await next('N');
    expect(lens.chosen!.mark, 1);
    await tester.hitWords('door');
    await next('n');
    expect(lens.told.kinds[lens.told.marks[lens.chosen!.mark!].kind], 'door');
    lens.span.show(0, 5);
    await next('n');
    expect(lens.isChosenSeen, true, reason: 'it is brought into sight');
    // Without marks below it, nothing speaks of them.
    expect(allWords(tester), contains('2 marks'));
    await board.close();
  });

  testWidgets('a channel can be switched off, and its waves made higher', (tester) async {
    final (board, lens) = await looking(tester, heart());
    await tester.hitWords('aVR');
    expect((lens.lanes.length, lens.shown.contains(3)), (11, false));
    await tester.hitWords('None');
    expect(allWords(tester), contains('All channels are switched off'));
    await tester.hitWords('II');
    final before = lens.scaleOf(lens.told.channels[1]);
    await tester.hit(find.bySemanticsLabel('Higher waves of II'));
    final after = lens.scaleOf(lens.told.channels[1]);
    expect(after.high, closeTo(before.high / 1.5, 1e-9));
    lens.span.move(5);
    await pictured(tester);
    expect(lens.scaleOf(lens.told.channels[1]), after, reason: 'two places can be compared');
    await see(tester, 'heart-higher');
    await board.close();
  });

  testWidgets('a very large file shows its start, and all of it after a yes', (tester) async {
    final (board, lens) = await looking(tester, night(minutes: 2, quick: 30, notes: ['This recording was not finished.']));
    expect((lens.all, lens.span.from), (null, 0));
    expect(lens.span.to, closeTo(30, 1));
    expect(lens.window, isNotNull);
    for (final said in ['3.2 GB', 'Medium', 'Show all of it', 'as far as it was read', 'This recording was not finished.']) {
      expect(allWords(tester), contains(said));
    }
    await see(tester, 'sound-asks');
    lens.span.showAll();
    await pictured(tester);
    expect(lens.isTooFar, true);
    await see(tester, 'sound-asks-far');
    await tester.hitWords('Show all of it');
    await pictured(tester);
    expect((lens.isTooFar, lens.all != null, lens.asks), (false, true, null));
    await board.close();
  });

  testWidgets('numbers without a time are counted, and something empty says so', (tester) async {
    final (board, lens) = await looking(tester, Signals([Signal1('numbers', Float32List.fromList([for (var i = 0; i < 5000; i++) sin(i / 90) * 1200 + 3000]))], kind: 'signal_numbers'));
    expect(lens.words, '5,000 numbers');
    expect(lens.placeWords(2000), '2,000');
    expect(allWords(tester), contains('1,800 to 4,200'));
    expect(find.text('Pitches'), findsNothing);
    await see(tester, 'numbers');
    await board.close();
    final (empty, _) = await looking(tester, Signals([Signal1('sound', Float32List(0))], kind: 'wav', rate: 8));
    expect(allWords(tester), contains('There is nothing in it.'));
    await empty.close();
  });

  testWidgets('a file with nothing but notes shows them in time', (tester) async {
    final (board, lens) = await looking(tester, Signals(const [], rate: 1, lasts: 90, marks: const [('sleep', 0, 30), ('awake', 30, 60)], notes: const ['It has notes, and nothing that was measured.']));
    expect(allWords(tester), allOf(contains('nothing that was measured'), contains('awake'), isNot(contains('hannels'))));
    await tester.sendKeyEvent(LogicalKeyboardKey.keyN, character: 'n');
    await pictured(tester);
    expect(lens.chosen!.mark, 0);
    expect(allWords(tester), contains('30 s'));
    await see(tester, 'only-notes');
    await board.close();
  });

  testWidgets('many channels scroll, and a full window is drawn fast enough', (tester) async {
    final chance = Random(3);
    final (board, lens) = await looking(tester, Signals([
      for (var one = 0; one < 32; one++) Signal1('Fp$one', Float32List.fromList([for (var i = 0; i < 40000; i++) sin(i / 40 + one) * 30 + chance.nextDouble() * 60]), unit: 'µV'),
    ], rate: 200));
    await see(tester, 'brain');
    final way = tester.widget<SingleChildScrollView>(find.descendant(of: find.byType(StripView), matching: find.byType(SingleChildScrollView))).controller!;
    expect(way.position.maxScrollExtent, greaterThan(100));
    await tester.keyOf(LogicalKeyboardKey.arrowDown);
    expect(way.offset, greaterThan(0));
    final painter = tester.widgetList<CustomPaint>(find.descendant(of: find.byType(StripView), matching: find.byType(CustomPaint))).map((one) => one.painter).whereType<LanesPainter>().single;
    final watch = Stopwatch();
    lens.span.show(20, 150);
    for (var i = 0; i < 120; i++) {
      lens.span.move(0.1);
      final recorder = PictureRecorder();
      if (i == 20) watch.start();
      painter.paint(Canvas(recorder), const Size(1440, 700));
      recorder.endRecording().dispose();
    }
    final each = watch.elapsedMicroseconds / 100 / 1000;
    debugPrint('${lens.lanes.length} lanes with ${lens.window!.places} places: $each ms for a frame');
    expect(each, lessThan(8), reason: 'it is about twice as fast in the app itself');
    await board.close();
  });

  test('pitches that are not as many as they say never become a picture', () {
    final said = {'from': 0, 'to': 1, 'places': 2, 'rows': 2, 'lowest': 10, 'highest': 100, 'strong': base64Encode([1, 2, 3, 4]), 'is_exact': true, 'parts': 1, 'all_parts': 1};
    expect(Strengths(said).strong, hasLength(4));
    for (final (places, rows) in [(3, 2), (-2, -2), (1 << 40, 2), (0, 0)]) {
      expect(() => Strengths({...said, 'places': places, 'rows': rows}), throwsFormatException);
    }
  });

  test('a moment and a length are easy to read', () {
    expect([clockWords(0), clockWords(860.35, digits: 2), clockWords(3599.9996, digits: 3), clockWords(3605)], ['0:00:00', '0:14:20.35', '1:00:00.000', '1:00:05']);
    expect(clockWords(65, hasHours: false), '1:05');
    expect([longWords(0.00002), longWords(0.25), longWords(12.5), longWords(125), longWords(3600), longWords(29535)], ['20 µs', '250 ms', '12.5 s', '2 min 5 s', '1 h', '8 h 12 min']);
    expect([timeStep(60, 7), timeStep(0.02, 7), timeStep(3600, 7), timeStep(8 * 3600, 7), timeStep(1e7, 7)], [10, 0.005, 600, 7200, 1728000]);
    expect([digitsFor(60), digitsFor(0.5), digitsFor(0.005), digitsFor(0.01)], [0, 1, 3, 2]);
  });
}
