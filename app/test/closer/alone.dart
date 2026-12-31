// A step whose result is one file, and the board looking closer at it. The core is made up.

import 'package:cakrawala_app/core/door.dart';
import 'package:flutter/widgets.dart';
import 'package:flutter_test/flutter_test.dart';

import '../whole.dart';

/// `about` is what the core says of the file, and `read` answers what the lens asks.
Future<OneBoard> lookingAt(WidgetTester tester, {required Json about, required Object? Function(Json ask, bool knows) read, String theme = 'dark', Size size = const Size(1440, 900)}) async {
  final board = OneBoard(tester)..core.answer = (path, body) => switch (path.split('/').last) {
    'things' => {'names': ['sales'], 'bytes': [about['bytes']], 'left_out': 0, 'is_alone': true},
    'thing' when body == null => about,
    'thing' => read((body as Json)['ask'], body['knows'] == true),
    _ => null,
  };
  await board.open(cafeWith(steps: {'sales': {'results': [{'name': 'output', 'type': 'file', 'shows': 'nothing', 'is_there': true, 'is_old': false}]}}), size, theme);
  await tester.clickCard('sales');
  await tester.hitWords('Look closer');
  await drawn(tester);
  return board;
}

/// Pictures are made outside of the clock of the test.
Future<void> drawn(WidgetTester tester) async {
  for (var i = 0; i < 6; i++) {
    await tester.runAsync(() => Future<void>.delayed(const Duration(milliseconds: 15)));
    await tester.pump(const Duration(milliseconds: 16));
  }
}
