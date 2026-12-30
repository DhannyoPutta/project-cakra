// A chart with very many points, which has to answer the pointer within a frame.

import 'package:cakrawala_app/parts/chart/figure.dart';
import 'package:cakrawala_app/parts/chart/figure_view.dart';
import 'package:flutter/gestures.dart';
import 'package:flutter/widgets.dart';
import 'package:flutter_test/flutter_test.dart';

import '../../see.dart';
import 'pointing_test.dart' show chart, on, tip;

Figure cloudWith(int many) => Figure(<String, dynamic>{
  'is': 'chart', 'about': '$many points', 'now': <dynamic>[], 'left_out': <dynamic>[], 'bars': 'beside', 'answers': 'nearest',
  'up': <String, dynamic>{'from': null, 'is': 'number', 'is_whole': false, 'name': null, 'to': null},
  'across': <String, dynamic>{'from': null, 'is': 'number', 'is_whole': false, 'name': 'minutes', 'to': null}, 'series': [<String, dynamic>{'name': 'cups', 'colour': 'blue'}],
  'marks': [<String, dynamic>{'is': 'dots', 'series': 0, 'points': [for (var i = 0; i < many; i++) [(i * 7919 % 99991) / 100, (i * 104729 % 99989) / 100]]}],
});

void main() {
  /// Moves a pointer over so many points: how long it took to wake, and then for a frame.
  Future<({double wake, double middle, double late})> moved(WidgetTester tester, int many) async {
    await show(tester, Center(child: SizedBox(width: 900, child: FigureView(key: ValueKey(many), figure: cloudWith(many), title: 'Cloud'))), size: const Size(1000, 600));
    final box = tester.getRect(chart), mouse = await tester.createGesture(kind: PointerDeviceKind.mouse), times = <double>[];
    await mouse.addPointer(location: const Offset(5, 5));
    final wake = Stopwatch()..start();
    await mouse.moveTo(on(box, 0.1, 0.5));
    await tester.pump();
    wake.stop();
    for (var i = 0; i < 200; i++) {
      final watch = Stopwatch()..start();
      await mouse.moveTo(on(box, 0.1 + 0.8 * i / 200, 0.2 + 0.6 * (i * 37 % 100) / 100));
      await tester.pump(const Duration(milliseconds: 7));
      times.add(watch.elapsedMicroseconds / 1000);
    }
    expect(tip, findsOneWidget);
    await see(tester, 'many-$many');
    await mouse.removePointer();
    times.sort();
    return (wake: wake.elapsedMicroseconds / 1000, middle: times[100], late: times[189]);
  }

  testWidgets('100,000 points answer a pointer as fast as a few do', (tester) async {
    await moved(tester, 200);
    final few = await moved(tester, 200), many = await moved(tester, 100000);
    debugPrint('few $few');
    debugPrint('many $many');
    expect(many.middle, lessThan(few.middle + 7));
  });
}
