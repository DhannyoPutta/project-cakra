// The café, where the sales are one file, and somebody looks closer at it.

import 'package:cakrawala_app/closer/lens.dart';
import 'package:cakrawala_app/closer/stage.dart';
import 'package:cakrawala_app/core/door.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';

import '../whole.dart';

/// `about` is what the core says about the file, and `part` answers each `ask`.
Future<OneBoard> lookingAt(WidgetTester tester, {required Json about, required Object? Function(Json ask, bool knows) part, String theme = 'dark', Size size = const Size(1440, 900)}) async {
  final board = OneBoard(tester)..core.answer = (path, body) => switch (path.split('/').last) {
    'things' => {'names': ['data'], 'bytes': [about['bytes']], 'left_out': 0, 'is_alone': true},
    'thing' when body == null => {
      'why': 'its start says so', 'about': <String, dynamic>{}, 'can': [{'kind': about['kind'], 'words': about['words']}, {'kind': 'bytes', 'words': 'bytes'}], ...about,
    },
    'thing' => part((body! as Json)['ask'] as Json, (body as Json)['knows'] as bool),
    _ => null,
  };
  await board.open(cafeWith(steps: {'sales': {'results': [{'name': 'output', 'type': 'log', 'shows': 'text', 'is_there': true, 'is_old': false}]}}), size, theme);
  await tester.clickCard('sales');
  await tester.sendKeyEvent(LogicalKeyboardKey.keyL);
  await settle(tester);
  return board;
}

T lensAt<T extends Lens>(WidgetTester tester) => tester.widget<Stage>(find.byType(Stage)).closer.lens! as T;
