// How the row on top of an area uses its room, against `crates/cli/page/src/parts/tabs.css`.

import 'package:cakrawala_app/parts/tabs.dart';
import 'package:flutter/widgets.dart';
import 'package:flutter_test/flutter_test.dart';

import '../see.dart';

const _name = Key('name'), _end = Key('end');

void main() {
  /// A name of 60, tabs of 100 and an end of 40, all 16 apart. The row keeps 16 free before them and 8 behind.
  Future<void> put(WidgetTester tester, {required double wide, required int tabs}) => show(tester, Align(alignment: Alignment.topLeft, child: SizedBox(
    width: wide,
    child: Bar(
      end: const [SizedBox(key: _end, width: 40, height: 24)],
      children: [
        const SizedBox(key: _name, width: 60, height: 37),
        Tabs(at: 0, count: tabs, onGo: (_) {}, children: [
          for (var i = 0; i < tabs; i++) Tab('$i', key: ValueKey(i), isOn: i == 0, onPress: () {}, child: const SizedBox(width: 100, height: 19)),
        ]),
      ],
    ),
  )));

  Offset at(WidgetTester tester, Key key) => tester.getTopLeft(find.byKey(key)) - tester.getTopLeft(find.byType(Bar));
  Offset tab(WidgetTester tester, int i) => at(tester, ValueKey(i));
  double high(WidgetTester tester) => tester.getSize(find.byType(Bar)).height;

  testWidgets('all of it stands in one line if there is room', (tester) async {
    await put(tester, wide: 600, tabs: 3);
    expect((at(tester, _name), tab(tester, 0), at(tester, _end)), (const Offset(16, 0), const Offset(92, 0), const Offset(552, 6.5)));
    expect(high(tester), 38);
  });

  testWidgets('tabs that wrap have whole lines for themselves, and the end stands below them', (tester) async {
    await put(tester, wide: 524, tabs: 6);
    expect([for (final i in [0, 3, 4]) tab(tester, i)], const [Offset(16, 37), Offset(364, 37), Offset(16, 74)]);
    expect((at(tester, _name), at(tester, _end)), (const Offset(16, 0), const Offset(476, 111)));
    expect(high(tester), 136);
  });

  testWidgets('the end stands beside the tabs, and not beside a name above them', (tester) async {
    await put(tester, wide: 534, tabs: 4);
    expect((at(tester, _name), tab(tester, 0), at(tester, _end)), (const Offset(16, 0), const Offset(16, 37), const Offset(486, 43.5)));
    expect(high(tester), 75);
  });
}
