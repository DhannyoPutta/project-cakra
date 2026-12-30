// What the canvas looks like. `SEE=/some/folder` keeps the pictures.

import 'package:cakrawala_app/canvas/tidy.dart';
import 'package:flutter_test/flutter_test.dart';

import '../cafe.dart';
import '../see.dart';
import 'bed.dart';

void main() {
  final (:cards, :wires) = cafe();
  final flow = (cards: cards, wires: wires, places: tidy(cards, wires));
  for (final theme in ['dark', 'light']) {
    testWidgets('the café, $theme', (tester) async {
      await tester.open(Bed(flow: flow), theme: theme);
      await tester.pump(const Duration(seconds: 1));
      await see(tester, 'cafe-$theme');
      expect(tester.takeException(), null);
    });
  }
}
