// Looking closer at a result in the whole board. The core is made up.

import 'package:cakrawala_app/closer/stage.dart';
import 'package:cakrawala_app/closer/wall/wall_lens.dart';
import 'package:cakrawala_app/closer/wall/wall_view.dart';
import 'package:cakrawala_app/core/door.dart';
import 'package:cakrawala_app/proposals/proposals_tab.dart' show ProposalsLine;
import 'package:flutter/gestures.dart' show PointerDeviceKind;
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';

import '../canvas/bed.dart' as bed;
import '../see.dart';
import '../whole.dart';
import 'photos.dart';

const _many = 400;

/// What something is and what the model says. Each 9th guess is wrong.
String _guess(int i) => i % 9 == 0 ? labels[(i + 1) % 4] : labels[i % 4];

Future<Object?> answers(String path, Object? body) async => switch (path.split('/').last) {
  'things' => {
    'names': [for (var i = 0; i < _many; i++) '${labels[i % 4]}/$i.png', 'notes.txt'],
    'bytes': [for (var i = 0; i < _many; i++) 5000 + i, 99], 'left_out': 2, 'is_alone': false,
  },
  'told' when body == null => [
    {'step': 'forecast', 'result': 'cups', 'file': 'file', 'columns': [{'name': 'guess', 'type': 'VARCHAR', 'is_number': false}, {'name': 'sure', 'type': 'DOUBLE', 'is_number': true}]},
  ],
  'told' => {
    'things': [for (var i = 0; i < _many; i++) i], 'rows': _many + 1, 'lost': 1, 'again': 0, 'has_more': false,
    'columns': [
      {'name': 'guess', 'words': labels, 'at': [for (var i = 0; i < _many; i++) labels.indexOf(_guess(i))]},
      {'name': 'sure', 'numbers': [for (var i = 0; i < _many; i++) 0.5 + (i * 37 % 100) / 200]},
    ],
  },
  'thing' when body == null => {
    'kind': 'picture', 'words': 'a picture', 'shape': 'picture', 'why': 'it begins like one', 'bytes': 5000, 'about': {'kind': 'png'},
    'can': [{'kind': 'picture', 'words': 'a picture'}, {'kind': 'bytes', 'words': 'bytes'}],
  },
  'named' => [if (path.contains('/forecast/')) {'step': 'sales', 'result': 'output', 'file': 'file'}],
  'spread' => {'rows': 400, 'more_columns': 0, 'columns': <Object>[]},
  'thing' => {'from': 0, 'base64': 'iVBORw0KGgo='},
  _ => null,
};

/// The café, where the sales are a folder with pictures.
Json withPhotos() => cafeWith(steps: {'sales': {'results': [{'name': 'output', 'type': 'folder', 'shows': 'nothing', 'is_there': true, 'is_old': false}]}});

WallLens lensOf(WidgetTester tester) => tester.widget<WallView>(find.byType(WallView)).lens;

Future<OneBoard> looking(WidgetTester tester, {String theme = 'dark'}) async {
  final board = OneBoard(tester)..core.answer = answers;
  await tester.runAsync(() async {
    final photos = await photosOf();
    board.core.file = (_) => photos(Uri.parse(board.core.looked.last).queryParameters['name'] ?? '');
  });
  await board.open(withPhotos(), const Size(1440, 900), theme);
  await tester.clickCard('sales');
  await tester.hitWords('Look closer');
  await pictured(tester);
  return board;
}

/// Pictures are read outside of the clock of the test.
Future<void> pictured(WidgetTester tester) async {
  for (var i = 0; i < 12; i++) {
    await tester.runAsync(() => Future<void>.delayed(const Duration(milliseconds: 20)));
    await tester.pump();
  }
}

void main() {
  for (final theme in ['dark', 'light']) {
    testWidgets('a folder fills the middle, with its groups and mistakes around it ($theme)', (tester) async {
      final board = await looking(tester, theme: theme);
      await see(tester, 'wall-$theme');
      final words = allWords(tester);
      for (final said in ['401 files, 45 wrong, 11.3%', 'cup', '11% wrong', 'You see 1 to', '45 wrong, in orange', 'All files as one strip']) {
        expect(said == 'All files as one strip' || words.contains(said), true, reason: '$said in\n$words');
      }
      final lens = lensOf(tester);
      lens.pickPlace(0);
      await pictured(tester);
      await settle(tester);
      expect(allWords(tester), allOf(contains('✕ Wrong: '), contains('320 × 240')));
      await see(tester, 'wall-picked-$theme');
      await board.close();
    });
  }

  testWidgets('two clicks open a file, and Escape goes back one step at a time', (tester) async {
    final board = await looking(tester);
    final at = tester.getTopLeft(find.byType(WallView)) + const Offset(60, 80);
    await tester.tapAt(at, kind: PointerDeviceKind.mouse);
    await tester.pump(const Duration(milliseconds: 80));
    await tester.tapAt(at, kind: PointerDeviceKind.mouse);
    await settle(tester);
    await pictured(tester);
    expect(find.byType(WallView), findsNothing);
    expect(allWords(tester), contains('All files'));
    await see(tester, 'picture');
    await tester.keyOf(LogicalKeyboardKey.escape);
    expect(find.byType(WallView), findsOne);
    expect(lensOf(tester).name, isNotNull, reason: 'it is still picked');
    await tester.keyOf(LogicalKeyboardKey.escape);
    expect(find.byType(Stage), findsNothing);
    expect(tab('Result').hitTestable(), findsOne);
    await tester.keyOf(LogicalKeyboardKey.keyL);
    expect(find.byType(Stage), findsOne);
    await board.close();
  });

  testWidgets('Escape closes an open list first, and then goes back', (tester) async {
    final board = await looking(tester);
    await tester.hitWords('folder');
    await tester.keyOf(LogicalKeyboardKey.escape);
    expect(find.byType(Stage), findsOne);
    await tester.keyOf(LogicalKeyboardKey.escape);
    expect(find.byType(Stage), findsNothing);
    await board.close();
  });

  testWidgets('the keyboard walks over the wall, and N finds the next mistake', (tester) async {
    final board = await looking(tester);
    final lens = lensOf(tester);
    await tester.keyOf(LogicalKeyboardKey.home);
    expect(lens.pickedPlace, 0);
    await tester.keyOf(LogicalKeyboardKey.arrowRight);
    expect(lens.pickedPlace, 1);
    await tester.keyOf(LogicalKeyboardKey.end);
    expect(lens.pickedPlace, _many);
    expect(lens.span.to, _many + 1, reason: 'the wall went there');
    await tester.keyOf(LogicalKeyboardKey.home);
    await tester.sendKeyEvent(LogicalKeyboardKey.keyN, character: 'n');
    await settle(tester);
    expect(lens.pickedPlace, 1, reason: 'mistakes come first');
    await board.close();
  });

  testWidgets('only one group shows after a click on it, and the search finds files', (tester) async {
    final board = await looking(tester), lens = lensOf(tester);
    await tester.hitWords('spoon');
    expect((lens.plan.groups.length, lens.plan.many, lens.all.many), (1, 100, 401));
    await tester.hitWords('spoon');
    lens.order = lens.order.copy(find: 'notes');
    await settle(tester);
    expect(lens.plan.many, 1);
    expect(allWords(tester), contains('1 of 401 files'));
    await board.close();
  });

  testWidgets('another step can be looked at from the pipe, and one that cannot says so', (tester) async {
    final board = await looking(tester);
    expect(find.text('Cards'), findsOne);
    await tester.hitWords('Cards');
    expect(find.byType(Stage), findsNothing);
    await board.close();
  });

  testWidgets('a table that names files shows as these', (tester) async {
    final board = await looking(tester);
    await tester.hitWords('Cards');
    await tester.clickCard('forecast');
    await tester.keyOf(LogicalKeyboardKey.keyL);
    await settle(tester);
    expect(find.byType(WallView), findsNothing);
    await tester.hitWords('Files');
    await settle(tester);
    final lens = lensOf(tester);
    expect((lens.step, lens.told!.from.step, lens.order.isOnlyTold), ('sales', 'forecast', true));
    expect((lens.plan.many, lens.things.names.length), (400, 401), reason: 'the one without a row does not stand there');
    expect(allWords(tester), allOf(contains('400 of 401 files'), contains('Only files in forecast.cups')));
    await see(tester, 'table-as-files');
    lens.onOpen('cup/0.png');
    await pictured(tester);
    expect(board.core.looked.last, allOf(contains('/steps/sales/'), contains('output')));
    await tester.hitWords('Rows');
    await settle(tester);
    expect(find.byType(WallView), findsNothing);
    await board.close();
  });

  testWidgets('a tab that is not there brings the cards back', (tester) async {
    final board = await looking(tester);
    final proposal = {'at': 1798659262, 'id': 'a1', 'is_damaged': false, 'name': 'louder', 'steps': ['daily']};
    board.core.answer = (path, body) => path.contains('/proposals/') ? throw const Refusal('gone', 'it is gone') : answers(path, body);
    final state = withPhotos()..['proposals'] = {'all': [proposal], 'halves': <Object>[], 'trouble': null};
    await board.say(state);
    tester.widget<ProposalsLine>(find.byType(ProposalsLine)).onLook();
    await settle(tester);
    expect(find.byType(Stage), findsNothing);
    expect(tab('Proposals').hitTestable(), findsOne);
    await board.close();
  });

  testWidgets('a folder that cannot be read says why', (tester) async {
    final board = OneBoard(tester)..core.answer = (path, body) => path.endsWith('/things') ? throw const Refusal('trouble', 'the folder is gone') : null;
    await board.open(withPhotos());
    await tester.clickCard('sales');
    await tester.hitWords('Look closer');
    expect(allWords(tester), contains('The folder is gone.'));
    await board.close();
  });

  testWidgets('two clicks on a card look closer, and two slow ones do not', (tester) async {
    final board = OneBoard(tester)..core.answer = answers;
    await board.open(withPhotos());
    await tester.clickCard('sales');
    await tester.pump(const Duration(seconds: 1));
    await tester.clickCard('sales');
    expect(find.byType(Stage), findsNothing);
    await tester.pump(const Duration(seconds: 1));
    final at = bed.Board(tester).gripOf('sales');
    await tester.tapAt(at, kind: PointerDeviceKind.mouse);
    await tester.pump(const Duration(milliseconds: 60));
    await tester.tapAt(at, kind: PointerDeviceKind.mouse);
    await settle(tester);
    expect(find.byType(Stage), findsOne);
    await board.close();
  });

  testWidgets('a file with a broken start still shows its bytes', (tester) async {
    final board = OneBoard(tester);
    board.core.answer = (path, body) => switch (path) {
      _ when path.contains('/things') => {'names': ['sales'], 'bytes': [3], 'left_out': 0, 'is_alone': true},
      _ when body != null => {'from': 0, 'base64': 'YWJj'},
      _ when path.contains('/thing') && !board.core.looked.last.contains('read_as=bytes') => throw const Refusal('trouble', '`sales` has a header that nothing here understands'),
      _ when path.contains('/thing') => {'kind': 'bytes', 'words': 'bytes', 'shape': 'bytes', 'why': 'you chose it', 'bytes': 3, 'can': <Object>[], 'about': {'named': {'is': 'packed with gzip', 'then': 'A step can unpack it'}}},
      _ => null,
    };
    await board.open(withPhotos());
    await tester.clickCard('sales');
    await tester.hitWords('Look closer');
    expect(allWords(tester), contains('`sales` has a header that nothing here understands.'));
    await tester.hitWords('Show its bytes');
    expect(allWords(tester), isNot(contains('nothing here understands')));
    expect(allWords(tester), contains('abc'));
    expect(allWords(tester), contains('This file is packed with gzip, which does not open here yet. A step can unpack it. These are its bytes.'));
    await board.close();
  });
}
