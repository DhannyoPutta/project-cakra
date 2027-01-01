// Things in space, in the whole board. The core is made up (`spaces.dart`).

import 'dart:convert';
import 'dart:math';
import 'dart:typed_data';
import 'dart:ui' show Canvas, PictureRecorder;

import 'package:cakrawala_app/closer/space/drawing.dart';
import 'package:cakrawala_app/closer/space/solid.dart';
import 'package:cakrawala_app/closer/space/space_lens.dart';
import 'package:cakrawala_app/closer/space/space_sides.dart' show nameBetween;
import 'package:cakrawala_app/closer/space/space_view.dart';
import 'package:cakrawala_app/closer/space/turning.dart';
import 'package:cakrawala_app/look/wear.dart';
import 'package:flutter/gestures.dart';
import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';
import 'package:flutter_test/flutter_test.dart';

import '../see.dart';
import '../whole.dart';
import 'alone.dart';
import 'spaces.dart';

Future<(OneBoard, SpaceLens)> looking(WidgetTester tester, Made made, {String theme = 'dark'}) async {
  final board = await lookingAt(tester, about: made.about, read: made.read, theme: theme);
  return (board, tester.widget<SpaceView>(find.byType(SpaceView)).lens);
}

/// Where a point shows on the screen.
Offset placeOf(WidgetTester tester, SpaceLens lens, At at) =>
  tester.getRect(find.descendant(of: find.byType(SpaceView), matching: find.byType(MouseRegion)).last).topLeft + lens.turning.see((x: at.$1, y: at.$2, z: at.$3))!.at;

Future<void> clickOn(WidgetTester tester, SpaceLens lens, At at) async {
  await tester.tapAt(placeOf(tester, lens, at), kind: PointerDeviceKind.mouse);
  await drawn(tester);
}

void main() {
  test('the name of a chain does not run into its numbers', () {
    expect(nameBetween(200, 8, 40, 24), 80, reason: 'in the middle');
    // The chain of a ribosome from 2 to 1534, with little room.
    expect(nameBetween(100, 8, 44, 26), 100 - 26 - 8 - 44);
    expect(nameBetween(94, 8, 44, 26), 8 + 8, reason: 'just enough');
    expect(nameBetween(93, 8, 44, 26), null);
  });

  test('where nothing is close by, all that is far away stays', () {
    String packed(Iterable<double> all) => base64Encode(Float32List.fromList([...all]).buffer.asUint8List());
    String counted(List<int> all) => base64Encode(Uint32List.fromList(all).buffer.asUint8List());
    Solid solid(List<int> ids, List<double> points, List<int> faces) => Solid({
      'ids': counted(ids), 'points': packed(points), 'measures': packed([for (final one in ids) one.toDouble()]), 'faces': counted(faces), 'bonds': counted(const []), 'colours': '', 'by': const <Object>[], 'shown': 1, 'all': 2,
    });
    final far = solid([0, 1, 2], [0, 0, 0, 9, 0, 0, 0, 9, 0], [0, 1, 2]), both = far.and(solid([], [], []), (x: 4, y: 4, z: -1), (x: 5, y: 5, z: 1));
    expect(both.points, far.points);
    expect(both.measures, far.measures);
    expect(both.faces, [0, 1, 2]);
  });

  test('bonds stay where others come beside them', () {
    Solid solid(List<int> ids, List<int> bonds) => Solid({
      'ids': base64Encode(Uint32List.fromList(ids).buffer.asUint8List()), 'points': base64Encode(Float32List.fromList([for (final id in ids) ...[id.toDouble(), 0.0, 0.0]]).buffer.asUint8List()),
      'measures': '', 'faces': '', 'bonds': base64Encode(Uint32List.fromList(bonds).buffer.asUint8List()), 'colours': '', 'by': const <Object>[], 'shown': ids.length, 'all': ids.length,
    });
    // 5 is there twice, with the same bond to 6.
    final both = solid([3, 4, 5, 6], [0, 1, 2, 3]).more(solid([5, 6, 7], [0, 1, 1, 2]));
    expect(both.ids, [3, 4, 5, 6, 7]);
    expect(both.bonds, [0, 1, 2, 3, 3, 4]);
    // Only 5 comes again, and it still holds on to both of its neighbours.
    final again = solid([4, 5, 6], [0, 1, 1, 2]).more(solid([5], []));
    expect(again.ids, [4, 6, 5]);
    expect(again.bonds, [0, 2, 2, 1]);
  });

  testWidgets('it begins in the colours of what has several groups', (tester) async {
    final made = Made('pdb', const [(0, 0, 0), (1, 0, 0), (0, 1, 0), (0, 0, 1)], what: 'atoms', by: const {
      'part': (['protein'], [0, 0, 0, 0]), 'chain': (['A', 'B'], [0, 0, 1, 1]),
    });
    final (board, lens) = await looking(tester, made);
    expect(lens.tonesBy, 'chain');
    await board.close();
  });

  for (final theme in ['dark', 'light']) {
    testWidgets('a protein shows its parts, and how sure the model is along the chains ($theme)', (tester) async {
      final made = protein();
      final (board, lens) = await looking(tester, made, theme: theme);
      lens.turning.roll(const Offset(90, 60));
      await drawn(tester);
      await see(tester, 'protein-$theme');
      final words = allWords(tester);
      for (final said in ['2,004 atoms, PDB', 'helix', 'ligand', 'Along the chains: how sure the model is', 'orange: less than 70% sure', 'All 396 parts of the chains show', 'A MADE-UP FOLD WITH A LIGAND']) {
        expect(words, contains(said));
      }
      lens.pick(1981, (x: made.points[1981].$1, y: made.points[1981].$2, z: made.points[1981].$3));
      await drawn(tester);
      await see(tester, 'protein-chain-$theme');
      lens.tonesBy = 'measure';
      await drawn(tester);
      await see(tester, 'protein-sure-$theme');
      lens.showsAs = As.filled;
      await drawn(tester);
      expect(allWords(tester), contains('All atoms show'));
      await see(tester, 'protein-filled-$theme');
      await board.close();
    });

    testWidgets('a room shows in its colours, and as heights ($theme)', (tester) async {
      final (board, lens) = await looking(tester, room(), theme: theme);
      await see(tester, 'room-$theme');
      expect(allWords(tester), contains('The file does not say in which unit.'));
      lens.tonesBy = 'height';
      lens.span.show(0, 60);
      await drawn(tester);
      await see(tester, 'room-heights-$theme');
      expect(lens.solid!.shown, lessThan(60000), reason: 'the upper half of the walls is cut off');
      await board.close();
    });

    testWidgets('a shape to print says whether it is closed ($theme)', (tester) async {
      final (board, _) = await looking(tester, ring(), theme: theme);
      await see(tester, 'print-$theme');
      for (final said in ['21,600 faces, STL', 'yes, all around', 'An STL file does not say in which unit.', 'handle']) {
        expect(allWords(tester), contains(said));
      }
      await board.close();
    });

    testWidgets('a small molecule shows its bonds ($theme)', (tester) async {
      final (board, lens) = await looking(tester, ethanol(), theme: theme);
      expect(lens.showsAs, As.balls);
      await see(tester, 'ethanol-$theme');
      await board.close();
    });
  }

  testWidgets('between two picked atoms it says how far that is', (tester) async {
    final made = ethanol();
    final (board, lens) = await looking(tester, made);
    await clickOn(tester, lens, made.points[2]);
    expect(lens.chosen!.id, 2);
    expect(allWords(tester), contains('0.90 Å'), reason: 'the nearest one is the H at its side');
    await tester.sendKeyDownEvent(LogicalKeyboardKey.shiftLeft);
    await clickOn(tester, lens, made.points[4]);
    await tester.sendKeyUpEvent(LogicalKeyboardKey.shiftLeft);
    final away = awayFrom(made.points[2], made.points[4]);
    expect((lens.chosen!.id, lens.second!.id), (2, 4));
    expect(lens.between, closeTo(away, 1e-5));
    expect(allWords(tester), contains('${away.toStringAsFixed(2)} Å'));
    await see(tester, 'ethanol-two-dark');
    await board.close();
  });

  testWidgets('dragging turns it, Shift and dragging moves it, the wheel goes closer, and R goes back', (tester) async {
    final made = protein();
    final (board, lens) = await looking(tester, made);
    final turning = lens.turning, start = [...turning.turn], room = tester.getRect(find.byType(SpaceView));
    await tester.dragFrom(room.center, const Offset(80, 0), kind: PointerDeviceKind.mouse);
    await drawn(tester);
    expect(turning.turn, isNot(start));
    expect(turning.middle, turning.centre);
    expect(lens.chosen, isNull, reason: 'that was no click');
    await tester.sendKeyDownEvent(LogicalKeyboardKey.shiftLeft);
    final turned = [...turning.turn];
    await tester.dragFrom(room.center, const Offset(80, 0), kind: PointerDeviceKind.mouse);
    await tester.sendKeyUpEvent(LogicalKeyboardKey.shiftLeft);
    await drawn(tester);
    expect(turning.turn, turned);
    expect(turning.middle, isNot(turning.centre));
    await tester.sendKeyEvent(LogicalKeyboardKey.keyR, character: 'r');
    await drawn(tester);
    expect(turning.turn, start);
    expect(turning.isStart, true);
    // Nothing turns by itself.
    await tester.pump(const Duration(seconds: 3));
    expect(turning.turn, start);
    final at = made.points[1990], before = placeOf(tester, lens, at), mouse = TestPointer(1, PointerDeviceKind.mouse)..hover(before);
    await tester.sendEventToBinding(mouse.scroll(const Offset(0, -200)));
    await drawn(tester);
    expect(turning.zoom, closeTo(1.65, 0.01));
    expect((placeOf(tester, lens, at) - before).distance, lessThan(12), reason: 'what is under the pointer stays there');
    await tester.keyOf(LogicalKeyboardKey.arrowRight);
    expect(turning.turn, isNot(start));
    await board.close();
  });

  testWidgets('a click on a group hides it, and a hidden thing that is picked says so', (tester) async {
    final made = protein();
    final (board, lens) = await looking(tester, made);
    lens.showsAs = As.filled;
    lens.goTo(1985, (x: made.points[1985].$1, y: made.points[1985].$2, z: made.points[1985].$3));
    await drawn(tester);
    expect(allWords(tester), contains('C6 of LIG 401 in A'));
    await tester.hitWords('ligand');
    await drawn(tester);
    expect(made.asked.lastWhere((ask) => ask['is'] == 'part')['hide'], {'by': 0, 'groups': [3]});
    expect(lens.solid!.ids.length, 1980);
    expect(allWords(tester), contains('It is hidden now.'));
    await tester.hitWords('Show it');
    await drawn(tester);
    expect(lens.solid!.ids.length, 2004);
    expect(allWords(tester), isNot(contains('It is hidden now.')));
    lens.turning.bring((x: 40, y: 0, z: 0));
    await drawn(tester);
    expect(allWords(tester), contains('It is out of sight now.'));
    await board.close();
  });

  testWidgets('a click on a ribbon picks its part, and shows the atoms around it', (tester) async {
    final made = protein();
    final (board, lens) = await looking(tester, made);
    expect(lens.showsAs, As.ribbon);
    expect(made.asked.where((ask) => ask['is'] == 'part').every((ask) => ask['beside'] == true), true, reason: 'nobody needs the other atoms');
    expect(lens.solid!.ids.length, 24);
    // Where somebody sees a part, and nothing lies before it.
    final drawing = lens.drawingIn(Look.of(tester.element(find.byType(SpaceView))).colours);
    final part = [for (var id = 1; id < 1980; id += 5) id].firstWhere((id) {
      final at = made.points[id], seen = lens.turning.see((x: at.$1, y: at.$2, z: at.$3))!;
      return (drawing!.faceAt(lens.turning, seen.at)?.depth ?? 1e9) < seen.depth + 0.6;
    });
    await clickOn(tester, lens, made.points[part]);
    expect(((lens.chosen!.id - part) / 5).abs(), lessThanOrEqualTo(1), reason: 'that part, or the one beside it');
    expect(lens.chosen!.id % 5, 1, reason: 'the middle of a part');
    final ids = lens.solid!.ids;
    expect(ids, contains(lens.chosen!.id + 3), reason: 'all of its atoms are there');
    expect(ids.length, ids.toSet().length, reason: 'none is there twice');
    await see(tester, 'ribbon-picked-dark');
    lens.pickNothing();
    await drawn(tester);
    expect(lens.solid!.ids.length, 24);
    await board.close();
  });

  testWidgets('a large molecule turns with fewer faces, and shows all of them when it rests', (tester) async {
    // A long way that is wound up. Each part has 5 atoms.
    final made = Made('mmcif', [for (var i = 0; i < 7500; i++) (20 * cos(i / 300), 20 * sin(i / 300), i / 100)], what: 'atoms', unit: 'Å', names: [for (var i = 0; i < 7500; i++) 'C$i'], by: {
      'part': (const ['loop'], List.filled(7500, 0)), 'chain': (const ['A'], List.filled(7500, 0)), 'element': (const ['C'], List.filled(7500, 0)),
    }, chains: [chainOf('A', [for (var part = 0; part < 1500; part++) 5 * part + 1])]);
    final (board, lens) = await looking(tester, made);
    final colours = Look.of(tester.element(find.byType(SpaceView))).colours;
    final all = lens.drawingIn(colours)!, middle = tester.getCenter(find.byType(SpaceView));
    expect(identical(lens.shownIn(colours), all), true);
    final hand = await tester.startGesture(middle, kind: PointerDeviceKind.mouse);
    await hand.moveBy(const Offset(30, 10));
    await tester.pump(const Duration(milliseconds: 16));
    expect(lens.shownIn(colours)!.faces, lessThan(all.faces * 0.6));
    expect(lens.shownIn(colours)!.discs, all.discs, reason: 'what lies beside the chains stays');
    await tester.pump(const Duration(milliseconds: 300));
    expect(identical(lens.shownIn(colours), all), true, reason: 'nothing moves, although the button is still down');
    await hand.up();
    await board.close();
  });

  test('a line far away is drawn with fewer discs, without a hole', () {
    for (final most in [1000, 500]) {
      final discs = Discs()..line((x: -10, y: 0, z: 0), (x: 10, y: 0, z: 0), 0.05, 0xffffff, 0xffffff, most: most);
      final drawing = Drawing(discs: discs), turning = Turning()
        ..room = const Size(400, 400)
        ..far = 10;
      int seen(double zoom) {
        turning.toStart();
        turning.zoomAt(zoom, const Offset(200, 200));
        final recorder = PictureRecorder();
        drawing.draw(Canvas(recorder), turning, 0xff000000);
        recorder.endRecording().dispose();
        return drawing.seen;
      }

      final near = seen(1), far = seen(0.4);
      expect(near, drawing.discs, reason: 'here each of them is needed');
      expect(far, lessThan(drawing.discs * 0.6));
      // Each part has two discs, and is at least 0.8 from its middle to its edge on the screen.
      expect(20 * turning.scale / (far / 2), lessThan(0.8), reason: 'so far they are from each other');
    }
  });

  testWidgets('a smaller molecule keeps all of its faces while it turns', (tester) async {
    final (board, lens) = await looking(tester, protein());
    final colours = Look.of(tester.element(find.byType(SpaceView))).colours, all = lens.drawingIn(colours);
    lens.moves();
    expect(identical(lens.shownIn(colours), all), true);
    await board.close();
  });

  testWidgets('what opened as atoms can show as ribbons too', (tester) async {
    final made = Made('mmcif', [for (var i = 0; i < 20; i++) (i * 0.7, i.isEven ? 0.5 : 0, 0)], what: 'atoms', unit: 'Å', names: [for (var i = 0; i < 20; i++) 'C$i'], by: {
      'part': (const ['loop'], List.filled(20, 0)), 'chain': (const ['A'], List.filled(20, 0)), 'element': (const ['C'], List.filled(20, 0)),
    }, chains: [chainOf('A', [1, 6, 11, 16])]);
    final (board, lens) = await looking(tester, made);
    expect(lens.showsAs, As.balls, reason: 'four parts are too few for it');
    final before = lens.drawingIn(Look.of(tester.element(find.byType(SpaceView))).colours);
    lens.showsAs = As.ribbon;
    expect(lens.drawingIn(Look.of(tester.element(find.byType(SpaceView))).colours), same(before), reason: 'what shows stays until the chains have come');
    await drawn(tester);
    expect(tester.takeException(), isNull);
    expect(allWords(tester), contains('All 4 parts of the chains show'));
    await board.close();
  });

  testWidgets('a part that shows as a ball can be picked', (tester) async {
    final made = Made('pdb', [for (var i = 0; i < 60; i++) ((i ~/ 5) * (i >= 55 ? 6.0 : 3.5) + (i % 5) * 0.2, 0.3 * (i % 2), 0)], what: 'atoms', unit: 'Å', names: [for (var i = 0; i < 60; i++) 'C$i'], by: {
      'part': (const ['loop'], List.filled(60, 0)), 'chain': (const ['A'], List.filled(60, 0)), 'element': (const ['C'], List.filled(60, 0)),
    }, chains: [chainOf('A', [for (var i = 1; i < 60; i += 5) i])]);
    final (board, lens) = await looking(tester, made);
    expect(lens.showsAs, As.ribbon);
    await clickOn(tester, lens, made.points[56]);
    expect(lens.chosen?.id, 56, reason: 'nothing is near to the last part');
    await board.close();
  });

  testWidgets('a hidden group hides its ribbons, and its atoms too', (tester) async {
    final made = protein();
    final (board, lens) = await looking(tester, made);
    lens.pick(1, (x: made.points[1].$1, y: made.points[1].$2, z: made.points[1].$3));
    await drawn(tester);
    await tester.hitWords('helix');
    await drawn(tester);
    expect(allWords(tester), contains('It is hidden now.'));
    expect(allWords(tester), contains('156 parts of the chains show'));
    await tester.hitWords('Show it');
    await drawn(tester);
    expect(allWords(tester), contains('All 396 parts of the chains show'));
    lens.pick(1985, (x: made.points[1985].$1, y: made.points[1985].$2, z: made.points[1985].$3));
    await drawn(tester);
    await tester.hitWords('ligand');
    await drawn(tester);
    expect(allWords(tester), contains('It is hidden now.'));
    await board.close();
  });

  testWidgets('a file that does not say what is a helix says so', (tester) async {
    final (board, _) = await looking(tester, protein(folds: 'worked out'));
    expect(allWords(tester), contains('The file does not say what is a helix'));
    await board.close();
  });

  testWidgets('a click in the strip goes to that part of the chain', (tester) async {
    final made = protein();
    final (board, lens) = await looking(tester, made);
    final strip = tester.getRect(find.bySemanticsLabel('How sure the model is along the chain'));
    await tester.tapAt(strip.centerLeft + Offset((strip.width - 6) / 396 * 50.5, 0), kind: PointerDeviceKind.mouse);
    await drawn(tester);
    expect(lens.chosen!.id, 251, reason: 'the CA of the 51st part');
    expect(allWords(tester), contains('CA of GLY 51 in A'));
    await tester.keyOf(LogicalKeyboardKey.arrowRight);
    await drawn(tester);
    expect(lens.chosen!.id, 256);
    await board.close();
  });

  testWidgets('a measured structure says how much it moves, and never how sure it is', (tester) async {
    final (board, lens) = await looking(tester, protein(isGuessed: false, models: 4));
    final words = allWords(tester);
    expect(words, contains('how much each part moves'));
    expect(words, isNot(contains('sure')));
    expect(words, contains('1 of 4'));
    lens.pick(0, (x: 0, y: 0, z: 0));
    await drawn(tester);
    lens.model = 2;
    await drawn(tester);
    expect(lens.solid!.ids.first, 2 * 2004 + 1980, reason: 'only what lies beside the ribbons');
    expect(allWords(tester), contains('It is in model 1.'));
    lens.showsAs = As.filled;
    await drawn(tester);
    expect(lens.solid!.ids.first, 2 * 2004);
    lens.showsAs = As.ribbon;
    await drawn(tester);
    await see(tester, 'models-dark');
    await board.close();
  });

  testWidgets('from near, what was left out is there', (tester) async {
    final made = room(many: 250000);
    final (board, lens) = await looking(tester, made);
    expect(allWords(tester), contains('of 250,000 points show, closer there are more'));
    lens.turning.bring((x: 3, y: 2.2, z: 1), around: 0.5);
    await drawn(tester);
    final near = made.asked.last['within'] as List?;
    expect(near, isNotNull);
    final solid = lens.solid!, ids = solid.ids.toSet();
    expect(ids.length, solid.ids.length, reason: 'none is there twice');
    final ball = [for (var i = 9; i < 250000; i += 10) i];
    expect(ball.every(ids.contains), true, reason: 'all of the ball');
    await see(tester, 'room-near-dark');
    final asked = made.asked.length;
    lens.turning.roll(const Offset(30, 0));
    await drawn(tester);
    expect(made.asked.length, asked, reason: 'it is there already');
    await board.close();
  });

  testWidgets('what lies far outside is said, and one can go to the rest', (tester) async {
    final (board, lens) = await looking(tester, room(hasFar: true, hasColours: false));
    expect(allWords(tester), contains('A few points lie far away from all others.'));
    await see(tester, 'room-far-dark');
    await tester.hitWords('Most of it');
    await drawn(tester);
    expect(lens.turning.zoom, greaterThan(4));
    await board.close();
  });

  testWidgets('a corner of a shape can be picked, also where a face is large', (tester) async {
    final made = block();
    final (board, lens) = await looking(tester, made);
    await see(tester, 'block-dark');
    lens.turning.from('Front');
    await drawn(tester);
    // Beside the upper right corner of the front, which is where z is highest.
    await clickOn(tester, lens, (38, 18, 10));
    expect(lens.chosen!.id, 7);
    await tester.sendKeyDownEvent(LogicalKeyboardKey.shiftLeft);
    await clickOn(tester, lens, (2, 2, 10));
    await tester.sendKeyUpEvent(LogicalKeyboardKey.shiftLeft);
    expect(lens.second!.id, 4);
    expect(lens.between, closeTo(44.7214, 1e-4));
    expect(allWords(tester), contains('44.72'));
    await board.close();
  });

  testWidgets('open edges and what is broken are said, and a lot to read asks first', (tester) async {
    final (board, _) = await looking(tester, ring(open: 14));
    expect(allWords(tester), contains('no, 14 open edges'));
    await board.close();
    final (turned, _) = await looking(tester, ring(open: 0));
    expect(allWords(tester), contains('Some of its faces look inside and others outside, so nobody can say how much fits into it.'));
    await turned.close();
    final (long, _) = await looking(tester, Made('stl', block().points, what: 'corners', faces: block().faces, inside: 8000, trouble: const {'behind': 1200}));
    expect(allWords(tester), contains('the file has 1,200 more bytes that belong to nothing.'));
    await long.close();
    final made = Made('pdb', protein().points, what: 'atoms', unit: 'Å', asksFirst: true, trouble: const {'lost': 3, 'first': 12, 'again': 1});
    final (next, _) = await looking(tester, made);
    expect(allWords(tester), contains('That reads all of it: Medium, 3.1 GB.'));
    await tester.hitWords('Read and show it');
    await drawn(tester);
    final words = allWords(tester);
    expect(words, contains('3 lines or rows make no sense and are left out, the first at 12.'));
    expect(words, contains('One atom has a second place'));
    await next.close();
  });

  testWidgets('a hundred thousand points and as many faces are drawn quickly', (tester) async {
    for (final (name, made) in [('points', room(many: 100000)), ('faces', ring(around: 500, about: 100, hasParts: false))]) {
      final (board, lens) = await looking(tester, made);
      expect(lens.solid!.shown, 100000);
      final watch = Stopwatch()..start();
      for (var i = 0; i < 60; i++) {
        lens.turning.roll(const Offset(3, 1));
        await tester.pump(const Duration(milliseconds: 16));
      }
      debugPrint('$name: ${watch.elapsedMicroseconds / 60000} ms for a frame');
      // This is the slow way to run it. Built for real, it takes a part of this.
      expect(watch.elapsedMilliseconds / 60, lessThan(60));
      await board.close();
    }
  });
}
