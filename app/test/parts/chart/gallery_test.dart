import 'package:flutter/widgets.dart';
import 'package:flutter_test/flutter_test.dart';

import '../../see.dart';
import 'cards.dart';

void main() {
  for (final theme in ['dark', 'light']) {
    for (var from = 0; from < examples.length; from += 9) {
      testWidgets('the gallery from $from, $theme', (tester) async {
        await show(tester, Cards(examples.skip(from).take(9).toList()), size: const Size(1174, 1300), theme: theme);
        await images(tester);
        await see(tester, 'gallery-$theme-${from ~/ 9}');
      });
    }
  }
}
