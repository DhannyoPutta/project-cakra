// What parts of the app draw for each other: drawings, pages and pictures that a step made.

import 'dart:convert';
import 'dart:typed_data';

import 'package:cakrawala_app/core/door.dart';
import 'package:cakrawala_app/core/here.dart';
import 'package:cakrawala_app/core/server.dart';
import 'package:cakrawala_app/drawn.dart';
import 'package:cakrawala_app/panel/seen.dart' show Seen;
import 'package:cakrawala_app/pictures/picture_of.dart' as svg;
import 'package:cakrawala_app/state.dart' hide cardOf;
import 'package:cakrawala_app/viewer/shown_page.dart';
import 'package:cakrawala_app/views/view_card.dart' show OwnPicture;
import 'package:flutter/widgets.dart';
import 'package:flutter_test/flutter_test.dart';

import 'png.dart';
import 'see.dart';
import 'whole.dart' hide tab;

Uint8List drawing(int width, int height, [String inside = '<rect width="9" height="9" fill="#3b8eea"/>']) =>
    utf8.encode('<svg xmlns="http://www.w3.org/2000/svg" width="$width" height="$height">$inside</svg>');

void main() {
  Finder shown() => find.byType(svg.PictureOf);

  Future<void> read(WidgetTester tester) async {
    // On a busy computer, it takes longer until there is something to see. The reader also waits for the clock of the test.
    for (var i = 0; i < 4 || i < 200 && shown().evaluate().isEmpty && allWords(tester).isEmpty; i++) {
      await tester.runAsync(() => Future<void>.delayed(const Duration(milliseconds: 30)));
      await tester.pump(const Duration(milliseconds: 1));
    }
  }

  Future<void> give(WidgetTester tester, Uint8List bytes, {Size room = const Size(1000, 800), String theme = 'dark'}) => show(
    tester, theme: theme,
    Align(alignment: Alignment.topLeft, child: ConstrainedBox(constraints: BoxConstraints.loose(room), child: Drawn(bytes, words: 'plot of chart'))),
  );

  testWidgets('a drawing has its own size, or as much of it as there is room', (tester) async {
    await give(tester, drawing(300, 200));
    await read(tester);
    expect(tester.getSize(shown()), const Size(300, 200));
    expect(find.bySemanticsLabel('plot of chart'), findsOne);
    await give(tester, drawing(300, 200), room: const Size(150, 800));
    await read(tester);
    expect(tester.getSize(shown()), const Size(150, 100));
    await give(tester, drawing(300, 200), room: const Size(900, 50));
    await read(tester);
    expect(tester.getSize(shown()), const Size(75, 50));
    expect(tester.takeException(), null);
  });

  for (final theme in ['dark', 'light']) {
    testWidgets('what does not show of it is said, $theme', (tester) async {
      await give(tester, drawing(300, 200, '<script>1</script><rect width="99" height="99" fill="#3b8eea" filter="url(#a)"/><filter id="a"><feTurbulence/></filter>'), room: const Size(400, 120), theme: theme);
      await read(tester);
      expect(allWords(tester), 'Not everything of it shows here: filters, scripts.');
      expect(tester.getSize(shown()).height, lessThan(120));
      expect(tester.getSize(shown()).aspectRatio, moreOrLessEquals(1.5));
      await see(tester, 'drawn $theme');
      await give(tester, utf8.encode('<svg'), theme: theme);
      await read(tester);
      expect(allWords(tester), 'This drawing cannot be shown: it is not whole, or it is no SVG.');
      expect(shown(), findsNothing);
    });
  }

  testWidgets('another drawing takes its place, also while the first is still read', (tester) async {
    await give(tester, drawing(300, 200));
    await read(tester);
    // This one is large enough to be read on the side. The old one stays until then, and nobody waits for it.
    await give(tester, drawing(500, 500, '<desc>${'x' * 600000}</desc><rect width="9" height="9"/>'));
    expect(tester.getSize(shown()), const Size(300, 200));
    await give(tester, drawing(40, 40));
    await read(tester);
    await read(tester);
    expect(tester.getSize(shown()), const Size(40, 40));
    // Gone while it is read.
    await give(tester, drawing(60, 60));
    await tester.pumpWidget(const SizedBox());
    await read(tester);
    expect(tester.takeException(), null);
  });

  group('a result', () {
    late Whole core;

    Future<void> open(WidgetTester tester, Uint8List bytes, Widget Function(BuildContext context) build) async {
      core = Whole()..file = (_) => bytes;
      final place = Align(alignment: Alignment.topLeft, child: SizedBox(width: 600, height: 400, child: Builder(builder: build)));
      await show(tester, Here(server: Server(core, 1), child: place));
      await read(tester);
    }

    Seen seen(String step) => Seen.of(Project(cafeWith()).steps!.firstWhere((one) => one.name == step), times: '1', timesOfCode: 1);

    testWidgets('that is a drawing shows here, and a page only says what it is', (tester) async {
      final step = seen('chart'), result = step.results.first;
      await open(tester, drawing(300, 200), (_) => pageOf(step, result));
      expect(core.looked.single, '/api/at/1/steps/chart/file?result=picture');
      expect(shown(), findsOne);
      expect(find.byType(ShownPage), findsNothing);
      await tester.pumpWidget(const SizedBox());
      // It may hold a drawing, and stays a page.
      await open(tester, utf8.encode('<!DOCTYPE html><html><body><svg></svg></body></html>'), (_) => pageOf(step, result));
      expect(shown(), findsNothing);
      expect(find.byType(ShownPage), findsOne);
    });

    testWidgets('of the history is a drawing or a picture', (tester) async {
      Widget of(BuildContext context) => pictureOf(context, (step: 'chart', result: 'picture', what: 'a', about: 'picture of chart'));
      await open(tester, drawing(300, 200), of);
      expect(shown(), findsOne);
      await tester.pumpWidget(const SizedBox());
      await open(tester, png(30, 20), of);
      expect(find.byType(OwnPicture), findsOne);
      expect(tester.getSize(find.byType(RawImage)), const Size(30, 20));
      await tester.pumpWidget(const SizedBox());
      await open(tester, png(30000, 30000, isEmpty: true), of);
      expect(allWords(tester), 'This picture is too large to show here: 30,000 x 30,000.');
    });

    testWidgets('that is not there says why', (tester) async {
      final step = seen('chart');
      for (final build in <Widget Function(BuildContext)>[
        (_) => pageOf(step, step.results.first), (context) => pictureOf(context, (step: 'chart', result: null, what: 'a', about: 'a')),
      ]) {
        core = Whole()..file = (_) => throw const Refusal('gone', 'the history does not have it any more');
        await tester.pumpWidget(const SizedBox());
        await show(tester, Here(server: Server(core, 1), child: Builder(builder: build)));
        await read(tester);
        expect(allWords(tester), 'the history does not have it any more.');
      }
    });
  });

  testWidgets('a drawing among the results of a step shows in the panel', (tester) async {
    final board = OneBoard(tester), chart = (cafeWith()['steps'] as List).cast<Json>().firstWhere((step) => step['name'] == 'chart');
    board.core.file = (_) => drawing(300, 200);
    await board.open(cafeWith(steps: {'chart': {'results': [for (final result in (chart['results'] as List).cast<Json>()) {...result, 'type': 'svg'}]}}));
    await tester.clickCard('chart');
    await read(tester);
    await settle(tester);
    expect(shown().hitTestable(), findsOne);
    await see(tester, 'drawn in the panel');
    await board.close();
  });
}
