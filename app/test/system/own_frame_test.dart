// Where somebody can take the window: only the free places, and none while a menu is open.

import 'package:cakrawala_app/parts/popup.dart';
import 'package:cakrawala_app/system/larger.dart';
import 'package:cakrawala_app/system/own_frame.dart';
import 'package:flutter/widgets.dart';
import 'package:flutter_test/flutter_test.dart';

import '../see.dart';
import 'fake.dart';

void main() {
  testWidgets('the system hears where the free places are, and again when they move', (tester) async {
    final fake = useFakeSystem(), node = FocusNode();
    addTearDown(node.dispose);
    Widget bar({double wide = 100, bool isOpen = false, bool isShown = true}) => Align(alignment: Alignment.topLeft, child: SizedBox(key: const Key('bar'), width: 300, height: 34, child: Row(children: [
      SizedBox(width: wide, child: Popup(title: 'Menu', opener: node, isOpen: isOpen, onClose: () {}, children: const [Text('one')], child: Focus(focusNode: node, child: const Text('tab')))),
      Expanded(child: Offstage(offstage: !isShown, child: const Grip())),
      const Grip(isFull: true, child: SizedBox(width: 46, height: 34)),
    ])));
    await show(tester, bar(), size: const Size(600, 200));
    final at = tester.getTopLeft(find.byKey(const Key('bar')));
    expect([for (final one in fake.free) one.shift(-at)], [const Rect.fromLTRB(100, 0, 254, 34)]);
    expect(fake.full!.shift(-at), const Rect.fromLTRB(254, 0, 300, 34));

    await show(tester, bar(wide: 150), size: const Size(600, 200));
    expect(fake.free.single.left - at.dx, 150);
    await show(tester, bar(isOpen: true), size: const Size(600, 200));
    expect([fake.free.length, fake.full != null], [0, true], reason: 'a click there closes the menu');
    await show(tester, bar(), size: const Size(600, 200));
    expect(fake.free, hasLength(1));
    await show(tester, bar(isShown: false), size: const Size(600, 200));
    expect(fake.free, isEmpty);

    fake.free = const [];
    larger.value = 1.25;
    addTearDown(() => larger.value = 1);
    await show(tester, bar(), size: const Size(600, 200));
    expect(fake.free, hasLength(1));
  });
}
