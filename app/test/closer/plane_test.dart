// Numbers in two directions, in the whole board. The core is made up (`planes.dart`).

import 'package:cakrawala_app/closer/plane/plane_lens.dart';
import 'package:cakrawala_app/closer/plane/plane_view.dart';
import 'package:cakrawala_app/core/door.dart';
import 'package:cakrawala_app/look/themes/dark.dart';
import 'package:flutter/gestures.dart';
import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';
import 'package:flutter_test/flutter_test.dart';

import '../see.dart';
import '../whole.dart';
import 'alone.dart';
import 'planes.dart';

PlaneLens lensOf(WidgetTester tester) => tester.widget<PlaneView>(find.byType(PlaneView)).lens;

Future<(OneBoard, PlaneLens)> looking(WidgetTester tester, Made made, {String theme = 'dark'}) async {
  final board = await lookingAt(tester, about: made.about, read: made.read, theme: theme);
  return (board, lensOf(tester));
}

/// Where a cell is on the screen.
Offset placeOf(WidgetTester tester, PlaneLens lens, int row, int column) {
  final room = tester.getRect(find.descendant(of: find.byType(PlaneView), matching: find.byType(MouseRegion)).last);
  return room.topLeft + lens.sight.rectOf(row, row + 1, column, column + 1).center;
}

void main() {
  for (final theme in ['dark', 'light']) {
    testWidgets('a matrix shows all of it, and what stands out ($theme)', (tester) async {
      final (board, lens) = await looking(tester, alike(), theme: theme);
      await see(tester, 'matrix-far-$theme');
      final words = allWords(tester);
      for (final said in ['1,200 x 1,200 numbers', 'Highest', '1.8', 'no number', '7,800 not a number (NaN)', 'You see all of it', 'Two colours around 0']) {
        expect(words, contains(said));
      }
      await tester.hitWords('Highest');
      await drawn(tester);
      expect((lens.chosenCell, lens.sight.isReadable), ((row: 401, column: 977), true));
      expect(lens.chosen!.row!.wide, 150, reason: 'all of its row in few places');
      await see(tester, 'matrix-near-$theme');
      lens.sight.zoomAt(1 / 8, lens.sight.room.center(Offset.zero));
      await drawn(tester);
      await see(tester, 'matrix-middle-$theme');
      await board.close();
    });

    testWidgets('a scan shows its slices from three sides ($theme)', (tester) async {
      final (board, lens) = await looking(tester, head(), theme: theme);
      expect([lens.down, lens.across, ...lens.at], [1, 0, 60, 72, 30]);
      expect(allWords(tester), contains('Depth'));
      lens.pickCell(110, 60);
      await drawn(tester);
      await see(tester, 'scan-above-$theme');
      await tester.hitWords('Side');
      await drawn(tester);
      expect([lens.down, lens.across, ...lens.at], [2, 1, 60, 110, 30], reason: 'the picked place is still there');
      expect(lens.chosenCell, (row: 30, column: 110));
      expect([lens.chosen!.row!.wide, lens.chosen!.column!.high], [144, 60], reason: 'the lines go in other directions now');
      await see(tester, 'scan-side-$theme');
      await board.close();
    });

    testWidgets('a tensor has a slider for its other direction ($theme)', (tester) async {
      final (board, lens) = await looking(tester, attention(), theme: theme);
      expect(lens.others, [0]);
      lens
        ..go(0, 3)
        ..pickCell(9, 6);
      await drawn(tester);
      expect(allWords(tester), contains('3 of 11'));
      await see(tester, 'tensor-$theme');
      lens.go(0, 5);
      await drawn(tester);
      expect(allWords(tester), contains('It is in another slice.'));
      await tester.hitWords('Show it');
      await drawn(tester);
      expect(lens.at[0], 3);
      await board.close();
    });
  }

  testWidgets('a click picks what one sees there, also if the place stands for many numbers', (tester) async {
    final (board, lens) = await looking(tester, alike());
    expect(lens.cells!.stepDown, greaterThan(1));
    await tester.tapAt(placeOf(tester, lens, 401, 977), kind: PointerDeviceKind.mouse);
    await drawn(tester);
    expect(lens.chosenCell, (row: 401, column: 977));
    expect(lens.chosen!.value, 1.8);
    expect(allWords(tester), contains('1.8'));
    await board.close();
  });

  testWidgets('the wheel goes closer around the pointer, dragging moves, and keys do both', (tester) async {
    final (board, lens) = await looking(tester, alike());
    final at = placeOf(tester, lens, 300, 300), mouse = TestPointer(1, PointerDeviceKind.mouse)..hover(at);
    await tester.sendEventToBinding(mouse.scroll(const Offset(0, -400)));
    await drawn(tester);
    expect(lens.sight.zoom, closeTo(2.718, 0.01));
    expect((placeOf(tester, lens, 300, 300) - at).distance, lessThan(2));
    final before = lens.sight.middle;
    await tester.dragFrom(at, const Offset(-80, 0), kind: PointerDeviceKind.mouse);
    await drawn(tester);
    expect(lens.sight.middle.dx, greaterThan(before.dx));
    expect(lens.chosen, isNull, reason: 'that was no click');
    await tester.sendKeyEvent(LogicalKeyboardKey.digit0, character: '0');
    expect(lens.sight.zoom, 1);
    lens.goTo(10, 10);
    await drawn(tester);
    await tester.keyOf(LogicalKeyboardKey.arrowRight);
    await tester.keyOf(LogicalKeyboardKey.arrowDown);
    expect(lens.chosenCell, (row: 11, column: 11));
    await tester.keyOf(LogicalKeyboardKey.end);
    expect(lens.sight.shows(1199, 1199), true);
    await board.close();
  });

  testWidgets('the colours can leave out the ends, and that is said', (tester) async {
    final (board, lens) = await looking(tester, alike());
    expect(allWords(tester), isNot(contains('over ')));
    await tester.hitWords('Middle 98%');
    expect(lens.isMiddle, true);
    expect(allWords(tester), contains('over 0.'));
    expect(allWords(tester), contains('beyond it'));
    await board.close();
  });

  testWidgets('a lot to read asks first, and the start of it shows meanwhile', (tester) async {
    final made = Made([40000, 50000], (at) => at[0] % 7 + at[1] % 5, asksFirst: true);
    final (board, lens) = await looking(tester, made);
    expect(allWords(tester), contains('Show all of it'));
    expect(allWords(tester), contains('Medium, 13 GB.'));
    expect((lens.cells!.fromRow, lens.cells!.isSingle), (0, true));
    expect(made.asked.every((ask) => ask['is'] != 'window' || (ask['rows'] as List)[1] < 100), true, reason: 'only what shows is read');
    await see(tester, 'asks');
    await board.close();
  });

  testWidgets('the same colours for all of a large file ask first, and come after a yes', (tester) async {
    final made = Made([12, 24, 24], (at) => at[0] * 10.0 + at[1], asksForAll: true);
    final (board, lens) = await looking(tester, made);
    double top() => lens.shadeIn(dark.colours)!.to;
    expect(top(), 83);
    await tester.hitWords('The same for all of the file');
    await drawn(tester);
    expect(allWords(tester), contains('Medium, 13 GB.'));
    expect((lens.isForAll, top()), (true, 83), reason: 'the colours stay until all of it was read');
    await see(tester, 'asks-for-all');
    await tester.hitWords('Read all of it');
    await drawn(tester);
    expect((lens.isForAll, top()), (true, 133));
    expect(allWords(tester), isNot(contains('Medium, 13 GB.')));
    await board.close();
  });

  testWidgets('without a yes, each plane keeps its own colours', (tester) async {
    final made = Made([12, 24, 24], (at) => at[0] * 10.0 + at[1], asksForAll: true);
    final (board, lens) = await looking(tester, made);
    lens.forAll(isOn: true);
    await drawn(tester);
    await tester.hitWords('The same for all of the file');
    await drawn(tester);
    expect(lens.isForAll, false);
    expect(allWords(tester), isNot(contains('Medium, 13 GB.')));
    await board.close();
  });

  testWidgets('a stack of slices opens in its middle, where there is something to see', (tester) async {
    for (final (shape, middle) in [([64, 12, 14], [32]), ([5, 9, 12, 14], [2, 4]), ([1, 12, 14], <int>[])]) {
      final (board, lens) = await looking(tester, Made(shape, (at) => at[0] * 1.0 + at[1]));
      expect([for (final axis in lens.others) lens.at[axis]], middle);
      await board.close();
    }
    final sides = [for (final (from, to) in [('right', 'left'), ('back', 'front'), ('bottom', 'top'), (null, null)]) {'step': 1.0, 'from': from, 'to': to}];
    final (board, lens) = await looking(tester, Made([10, 12, 14, 8], (at) => at[0] * 1.0 + at[3], kind: 'scan', more: {'sides': sides, 'unit': 'mm'}));
    expect([for (final axis in lens.others) lens.at[axis]], [7, 4]);
    await board.close();
  });

  testWidgets('one slice of a scan shows from its own side', (tester) async {
    for (final (one, other, view) in [('front', 'top', 'From the side'), ('left', 'top', 'From the front'), ('left', 'front', 'From above'), (null, null, 'From above')]) {
      Json side(String? to) => {'step': 1.0, 'from': switch (to) { 'front' => 'back', 'top' => 'bottom', 'left' => 'right', _ => null }, 'to': to};
      final made = Made([30, 20], (at) => at[0] * 1.0 + at[1], kind: 'scan', more: {'sides': [side(one), side(other)], 'unit': 'mm'});
      final (board, lens) = await looking(tester, made);
      expect((lens.down, lens.across, lens.view), (1, 0, view), reason: 'to the $one and the $other');
      await board.close();
    }
  });

  testWidgets('a file that ends early says so, and shows what is there', (tester) async {
    final made = Made([40, 30], (at) => at[0] * 1.0 + at[1], there: 700);
    final (board, lens) = await looking(tester, made);
    expect(allWords(tester), contains('The file ends early: 500 of its 1,200 numbers are not there.'));
    expect(lens.cells!.missing, [const Rect.fromLTRB(10, 23, 30, 24), const Rect.fromLTRB(0, 24, 30, 40)]);
    await see(tester, 'cut');
    lens.pickCell(39, 3);
    await drawn(tester);
    expect(allWords(tester), contains('not in the file'));
    await board.close();
  });

  testWidgets('nothing to show and trouble are said in words', (tester) async {
    final (empty, _) = await looking(tester, Made([0, 4], (_) => 0));
    expect(allWords(tester), contains('There are no numbers in it'));
    await empty.close();
  });

  testWidgets('moving over a large plane is quick to paint', (tester) async {
    final made = Made([20000, 30000], (at) => at[0] % 97 / 97 + at[1] % 89 / 89), board = await lookingAt(tester, about: made.about, read: (ask, knows) {
      // Nobody waits here until all of it is counted.
      if (ask['is'] == 'sum') return {...Made([20, 30], made.valueOf).read({'is': 'sum', 'of': {'down': 0, 'across': 1, 'at': [0, 0]}}, true)! as Map<String, dynamic>};
      return made.read({...ask, if ((ask['rows'] as List)[1] as int > 3000) ...{'rows': [0, 400], 'columns': [0, 600]}}, knows);
    }), lens = lensOf(tester);
    for (final (name, zoom) in [('cells', lens.sight.mostZoom), ('numbers', lens.sight.mostZoom * 0.68)]) {
      lens.sight.look(zoom: zoom, middle: const Offset(900, 900));
      await drawn(tester);
      final watch = Stopwatch()..start();
      for (var i = 0; i < 60; i++) {
        lens.sight.move(const Offset(1, 1));
        await tester.pump(const Duration(milliseconds: 16));
      }
      debugPrint('$name: ${watch.elapsedMicroseconds / 60000} ms for a frame');
      expect(watch.elapsedMilliseconds / 60, lessThan(16));
    }
    await board.close();
  });
}
