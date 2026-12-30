// Pictures of what somebody chose: the box, a mark that is in front, a drag, and a name that is off.

import 'package:flutter/widgets.dart';
import 'package:flutter_test/flutter_test.dart';

import 'package:cakrawala_app/parts/chart/pointing.dart';
import '../../see.dart';
import 'cards.dart';
import 'pointing_test.dart' show chart, mouseIn, on, settle, tip;

const _places = {
  'Stacked': (0.5, 0.5), 'Points with a trend': (0.86, 0.32), 'Table with colours': (0.95, 0.8), 'Line with an event': (0.5, 0.5), 'Heatmap': (0.5, 0.5),
  'Text with marks': (0.2, 0.1), 'Donut': (0.25, 0.3), 'Kaplan-Meier curve': (0.5, 0.5),
};

void main() {
  for (final theme in ['dark', 'light']) {
    for (final (i, MapEntry(key: title, value: (across, down))) in _places.entries.indexed) {
      testWidgets('$title with something chosen, $theme', (tester) async {
        await show(tester, Cards([exampleOf(title)]), size: const Size(402, 480), theme: theme);
        await images(tester);
        final box = tester.getRect(chart.evaluate().isEmpty ? find.byType(Pointing) : chart), mouse = await mouseIn(tester);
        final isKept = title == 'Points with a trend', isDrag = title == 'Kaplan-Meier curve';
        await mouse.moveTo(on(box, isDrag ? 0.3 : across, down));
        await settle(tester);
        if (isKept || isDrag) await mouse.down(on(box, isDrag ? 0.3 : across, down));
        if (isKept) await mouse.up();
        if (isDrag) await mouse.moveTo(on(box, 0.6, down));
        await settle(tester);
        expect(tip, isDrag ? findsNothing : findsOneWidget);
        await see(tester, 'tip-$theme-$i');
        if (isDrag) await mouse.up();
      });
    }
  }
}
