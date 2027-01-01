// A table in the middle of the board, with what its columns are like around it.

import 'package:cakrawala_app/closer/table_lens.dart';
import 'package:cakrawala_app/core/door.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';

import '../see.dart';
import '../whole.dart';
import 'one_file.dart';

Json _column(String name, String type, String kind, [Json more = const {}]) => {
  'name': name, 'type': type, 'is': kind, 'missing': 0, 'different': null, 'low': null, 'high': null, 'mean': null, 'quarters': null, 'low_day': null, 'high_day': null,
  'odd': 0, 'bins': <int>[], 'values': <Object>[], 'gaps': <int>[], ...more,
};

final _spread = {
  'rows': 1096, 'more_columns': 0, 'columns': [
    _column('date', 'DATE', 'day', {'different': 366, 'low': 1.0, 'high': 9.0, 'low_day': '2025-01-01 00:00:00', 'high_day': '2025-12-31 00:00:00', 'bins': [for (var i = 0; i < 40; i++) 27]}),
    _column('drink', 'VARCHAR', 'value', {'different': 3, 'values': [['latte', 520], ['espresso', 366], ['tea', 210]]}),
    _column('cups', 'BIGINT', 'number', {
      'different': 88, 'low': 2, 'high': 190, 'mean': 52.4, 'quarters': [30, 48, 71], 'missing': 130, 'bins': [for (var i = 0; i < 40; i++) i > 36 ? 1 : (90 - (i - 12).abs() * 5).clamp(0, 90)],
      'gaps': [for (var i = 0; i < 200; i++) i > 140 && i < 164 ? 5 : i == 20 ? 2 : 0],
    }),
    _column('note', 'VARCHAR', 'value', {'different': 990, 'missing': 1000, 'gaps': [for (var i = 0; i < 200; i++) 5]}),
    _column('tags', 'VARCHAR[]', 'other'),
  ],
};

Future<(OneBoard, TableLens)> _open(WidgetTester tester, {String theme = 'dark', bool isHeavy = false}) async {
  final board = OneBoard(tester)..core.answer = (path, body) => !path.endsWith('/spread') ? null
      : isHeavy && !((body! as Json)['knows'] as bool) ? {'asks': {'grade': 'heavy', 'words': 'heavy', 'work': 'reads 9 GB'}} : _spread;
  await board.open(cafeWith(), const Size(1440, 900), theme);
  await tester.clickCard('daily');
  await tester.sendKeyEvent(LogicalKeyboardKey.keyL);
  await settle(tester);
  return (board, lensAt<TableLens>(tester));
}

void main() {
  for (final theme in ['dark', 'light']) {
    testWidgets('each column says how its values are spread, and where some are missing ($theme)', (tester) async {
      final (board, lens) = await _open(tester, theme: theme);
      final words = allWords(tester);
      for (final said in ['most often latte', '2 to 190, 11.9% missing', '2025-01-01 to 2025-12-31', 'missing in 2 of 5 columns']) {
        expect(words, contains(said));
      }
      lens.pick(lens.columns[2]);
      await settle(tester);
      for (final said in ['about 48', '130, 11.9%']) {
        expect(allWords(tester), contains(said));
      }
      await see(tester, 'table-$theme');
      lens.pick(lens.columns[1]);
      await settle(tester);
      expect(allWords(tester), contains('Most frequent'));
      await board.close();
    });
  }

  testWidgets('a large table asks before all of it is read', (tester) async {
    final (board, lens) = await _open(tester, isHeavy: true);
    expect((lens.rows, allWords(tester).contains('That reads all of it: Heavy')), (null, true));
    await tester.hitWords('Look at all of it');
    await settle(tester);
    expect(lens.rows, 1096);
    await board.close();
  });

  testWidgets('a click on a frequent value shows only the rows with it, and the next one all of them', (tester) async {
    final (board, lens) = await _open(tester);
    lens.pick(lens.columns[1]);
    await settle(tester);
    await tester.hitWords('latte');
    Object? filters() => ((board.core.sent.last.$2 as Json)['sift'] as Json?)?['filters'];
    expect(filters(), [{'column': 'drink', 'among': ['latte']}]);
    await tester.hitWords('tea');
    expect(filters(), [{'column': 'drink', 'among': ['tea']}]);
    final many = board.core.looked.length;
    await tester.hitWords('tea');
    expect(board.core.looked.length, greaterThan(many));
    await board.close();
  });
}
