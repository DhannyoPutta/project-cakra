import 'package:cakrawala_app/parts/line.dart';
import 'package:flutter/widgets.dart';
import 'package:flutter_test/flutter_test.dart';

void main() {
  Future<List<double>> widths(WidgetTester tester, double room) async {
    await tester.pumpWidget(Directionality(textDirection: TextDirection.ltr, child: Align(alignment: Alignment.topLeft, child: ConstrainedBox(
      constraints: BoxConstraints(maxWidth: room),
      child: ShrinkingLine(gap: 10, children: [for (final wide in [50.0, 200.0]) SizedBox(key: ValueKey(wide), width: wide, height: 20)]),
    ))));
    return [for (final wide in [50.0, 200.0]) tester.getSize(find.byKey(ValueKey(wide))).width];
  }

  testWidgets('each is as wide as it wants, and all get narrower together', (tester) async {
    expect(await widths(tester, 500), [50, 200]);
    expect(await widths(tester, 135), [25, 100]);
  });
}
