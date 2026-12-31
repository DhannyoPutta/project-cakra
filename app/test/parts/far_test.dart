import 'package:cakrawala_app/parts/far.dart';
import 'package:flutter/widgets.dart';
import 'package:flutter_test/flutter_test.dart';

import '../see.dart';

void main() {
  testWidgets('from far away, small words keep their room, and nobody sees, hears or presses them', (tester) async {
    final hold = tester.ensureSemantics();
    var pressed = 0;
    final words = Near(child: GestureDetector(onTap: () => pressed++, child: const Text('forty cups')));
    Future<void> at({required bool isFar}) => show(tester, Center(child: Far(isFar: isFar, child: words)));
    await at(isFar: false);
    final room = tester.getRect(find.byType(Text)), layer = find.byType(Near);
    await tester.tap(find.byType(Text));
    expect((pressed, find.semantics.byLabel('forty cups').evaluate().length), (1, 1));
    expect(layer, paints..paragraph());

    final built = <String>[];
    debugOnRebuildDirtyWidget = (one, _) => built.add('${one.widget.runtimeType}');
    await at(isFar: true);
    debugOnRebuildDirtyWidget = null;
    expect(built.toSet().intersection({'Near', 'GestureDetector', 'Text'}), isEmpty);
    expect(tester.getRect(find.byType(Text)), room);
    await tester.tapAt(room.center);
    expect((pressed, find.semantics.byLabel('forty cups').evaluate().length), (1, 0));
    expect(layer, paintsNothing);

    await at(isFar: false);
    await tester.tap(find.byType(Text));
    expect((pressed, find.semantics.byLabel('forty cups').evaluate().length), (2, 1));
    hold.dispose();
  });

  testWidgets('anywhere else, nothing is far away', (tester) async {
    await show(tester, const Near(child: Text('forty cups')));
    expect(find.byType(Near), paints..paragraph());
  });
}
