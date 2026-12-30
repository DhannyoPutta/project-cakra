import 'package:cakrawala_app/look/path.dart';
import 'package:cakrawala_app/look/theme.dart';
import 'package:cakrawala_app/parts/picture.dart';
import 'package:cakrawala_app/parts/pictures.dart';
import 'package:flutter/widgets.dart';
import 'package:flutter_test/flutter_test.dart';

import '../see.dart';

void main() {
  test('every picture can be drawn, and stays within its edges', () {
    for (final MapEntry(key: name, value: layers) in pictures.entries) {
      expect(layers, isNotEmpty, reason: name);
      for (final MapEntry(key: layer, value: path) in layers.entries) {
        // The points that only pull at a curve can be a little outside.
        final box = pathOf(path).getBounds();
        expect(box.left >= 0 && box.top >= -1 && box.right <= 90 && box.bottom <= 42, isTrue, reason: '$name $layer $box');
      }
    }
  });

  for (final theme in ['dark', 'light']) {
    testWidgets('all pictures, $theme', (tester) async {
      await show(tester, theme: theme, size: const Size(1050, 380), Wrap(spacing: Gaps.m, runSpacing: Gaps.m, children: [
        for (final name in pictures.keys) SizedBox(width: 90, child: Picture(of: name)),
      ]));
      expect(tester.getSize(find.byType(Picture).first), const Size(90, 40));
      await see(tester, 'pictures-$theme');
    });
  }

  testWidgets('a part that nobody drew yet leaves its place empty', (tester) async {
    await show(tester, const SizedBox(width: 90, child: Picture(of: 'something_new')));
    expect(tester.takeException(), null);
  });
}
