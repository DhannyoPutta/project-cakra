import 'package:cakrawala_app/compare/different.dart';
import 'package:cakrawala_app/compare/two_versions.dart';
import 'package:cakrawala_app/core/door.dart';
import 'package:cakrawala_app/look/wear.dart';
import 'package:cakrawala_app/parts/fit_grid.dart';
import 'package:cakrawala_app/state.dart';
import 'package:flutter/widgets.dart';
import 'package:flutter_test/flutter_test.dart';

import '../see.dart';
import 'said.dart';

void main() {
  testWidgets('lines of both versions, as plain text and none out of view', (tester) async {
    final lines = [
      {'is': 'cut', 'text': ''}, {'is': 'same', 'text': 'SELECT'}, {'is': 'gone', 'text': '  old $hostile ${'long ' * 40}'}, {'is': 'new', 'text': ''},
      {'is': 'more', 'text': '1 more line is different'},
    ];
    await show(tester, InPage(size: const Size(300, 0), isLow: true, child: FileLines(listOf(lines, FileLine.new))));
    final words = wordsIn(tester);
    expect(words, contains(hostile));
    expect(words, contains('1 more line is different'));
    expect(tester.getSize(find.byType(FileLines)).width, 300);
    expect(tester.takeException(), null);
  });

  testWidgets('a table with more columns than there is room for goes sideways', (tester) async {
    final all = (allSaid()['tables'] as Json)['results'] as List, table = Difference(all.first as Json);
    await show(tester, InPage(size: const Size(260, 0), isLow: true, child: Builder(builder: (context) => Column(mainAxisSize: MainAxisSize.min, children: differentOf(context, table, (before: '10:25', now: 'Now'))))));
    expect(find.byType(RawScrollbar), findsOneWidget);
    expect(tester.takeException(), null);
    final words = wordsIn(tester);
    for (final part in ['shop', 'cups', '10:25', 'Now', 'no row', '2 of 40 rows are different, 1 is new.', 'New columns: price.', 'The rows are in another order.']) {
      expect(words, contains(part));
    }
  });

  testWidgets('only a value that is different stands out', (tester) async {
    final values = [
      {'step': 'total', 'result': 'output', 'before': '12', 'now': '120', 'is_same': false}, {'step': 'day', 'result': 'output', 'before': '3', 'now': '3', 'is_same': true},
    ];
    await show(tester, SizedBox(width: 400, child: ValuesTable(listOf(values, TwoValues.new), (before: '10:25', now: 'Now'))));
    final colours = Look.of(tester.element(find.byType(ValuesTable))).colours;
    Color? colourOf(String words) => tester.widget<RichText>(find.descendant(of: find.text(words).first, matching: find.byType(RichText))).text.style?.color;
    expect(colourOf('120'), colours.note);
    expect(colourOf('12'), isNot(colours.note));
    expect(colourOf('3'), isNot(colours.note));
  });

  testWidgets('boxes stand next to each other as long as there is room, equally high', (tester) async {
    Future<List<Rect>> boxes(double wide, {bool isEven = true}) async {
      await show(tester, Align(alignment: Alignment.topLeft, child: SizedBox(width: wide, child: FitGrid(least: 100, gap: 10, isEven: isEven, children: [
        // It has to work with parts that look at the room they have.
        for (final high in const [20.0, 50.0, 30.0]) LayoutBuilder(builder: (context, room) => SizedBox(height: high)),
      ]))));
      return [for (final box in find.byType(LayoutBuilder).evaluate().skip(1)) tester.getRect(find.byWidget(box.widget))];
    }

    final wide = await boxes(320);
    expect(wide.map((box) => (box.width, box.height)), everyElement((100.0, 50.0)));
    expect(wide.map((box) => box.top).toSet(), hasLength(1));
    expect((await boxes(320, isEven: false)).map((box) => box.height), [20, 50, 30]);
    final two = await boxes(250);
    expect(two.map((box) => (box.width, box.height)), [(120, 50), (120, 50), (120, 30)]);
    expect((await boxes(80)).map((box) => box.width), everyElement(80));
  });
}
