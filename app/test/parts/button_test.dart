import 'package:cakrawala_app/look/theme.dart';
import 'package:cakrawala_app/named.dart';
import 'package:cakrawala_app/parts/button.dart';
import 'package:cakrawala_app/parts/hint.dart';
import 'package:flutter/gestures.dart';
import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';
import 'package:flutter_test/flutter_test.dart';

import '../see.dart';

void main() {
  for (final theme in ['dark', 'light']) {
    testWidgets('all buttons, $theme', (tester) async {
      void nothing() {}
      await show(tester, theme: theme, size: const Size(560, 230), Column(crossAxisAlignment: CrossAxisAlignment.start, spacing: Gaps.m, children: [
        for (final isLow in [false, true])
          Buttons(children: [
            Button('Run 3 steps', kind: 'main', isLow: isLow, onPress: nothing),
            Button('Cancel', isLow: isLow, onPress: nothing),
            Button('Chosen', isLow: isLow, isOn: true, onPress: nothing),
            Button('Show all', kind: 'text', isLow: isLow, onPress: nothing),
            Button('Off', isLow: isLow, isOff: true, onPress: nothing),
            Button('Saving', isLow: isLow, isWorking: true, onPress: nothing),
            SignButton(words: 'Close', sign: Signs.close, isLow: isLow, onPress: nothing),
            SignButton(words: 'Looks', sign: Signs.looks, isLow: isLow, isOn: true, onPress: nothing),
          ]),
        Button('With a sign', sign: Signs.add, onPress: nothing),
        const Named('The step `forecast` needs `daily`.'),
      ]));
      await see(tester, 'buttons-$theme');
      expect(tester.takeException(), null);
    });
  }

  testWidgets('a button hears the pointer and the keyboard, and one that is off does not', (tester) async {
    var pressed = 0;
    await show(tester, Row(children: [Button('One', onPress: () => pressed += 1), Button('Off', isOff: true, onPress: () => pressed += 100)]));
    await tester.tap(find.text('One'));
    expect(pressed, 1);
    await tester.sendKeyEvent(LogicalKeyboardKey.enter);
    await tester.sendKeyEvent(LogicalKeyboardKey.space);
    expect(pressed, 3);
    await tester.sendKeyEvent(LogicalKeyboardKey.tab);
    await tester.sendKeyEvent(LogicalKeyboardKey.enter);
    await tester.tap(find.text('Off'));
    expect(pressed, 3);
  });

  testWidgets('a press that begins while a button is off does nothing, and gives it no keyboard', (tester) async {
    var pressed = 0;
    Future<void> put({required bool isOff}) => show(tester, Row(children: [Button('Yes', isOff: isOff, onPress: () => pressed += 1), Button('Other', onPress: () {})]));
    await put(isOff: true);
    await tester.tap(find.text('Other'));
    final before = FocusManager.instance.primaryFocus;
    await tester.tap(find.text('Yes'));
    await tester.pump();
    expect(FocusManager.instance.primaryFocus, before);
    // Held until it is on.
    final hand = await tester.startGesture(tester.getCenter(find.text('Yes')));
    await tester.pump(const Duration(milliseconds: 200));
    await put(isOff: false);
    await hand.up();
    await tester.pump();
    expect(pressed, 0);
    expect(FocusManager.instance.primaryFocus, before);
    await tester.tap(find.text('Yes'));
    expect(pressed, 1);
    // A key that is held is one press too.
    await put(isOff: true);
    await tester.sendKeyDownEvent(LogicalKeyboardKey.enter);
    await put(isOff: false);
    await tester.sendKeyRepeatEvent(LogicalKeyboardKey.enter);
    await tester.sendKeyUpEvent(LogicalKeyboardKey.enter);
    expect(pressed, 1);
  });

  testWidgets('a screen reader hears what it is and what it does', (tester) async {
    final semantics = tester.ensureSemantics();
    await show(tester, SignButton(words: 'Close', sign: Signs.close, about: 'Close the panel', isOpen: true, onPress: () {}));
    expect(
      tester.getSemantics(find.bySemanticsLabel('Close the panel')),
      isSemantics(label: 'Close the panel', tooltip: 'Close', isButton: true, isEnabled: true, hasEnabledState: true, isExpanded: true, hasExpandedState: true, hasTapAction: true, isFocusable: true),
    );
    semantics.dispose();
  });

  testWidgets('the hint shows after a moment and stays in the window', (tester) async {
    await show(tester, Align(alignment: Alignment.bottomRight, child: SignButton(words: 'What it does in some words', sign: Signs.more, onPress: () {})), size: const Size(300, 200));
    final pointer = await tester.createGesture(kind: PointerDeviceKind.mouse);
    await pointer.addPointer(location: Offset.zero);
    await pointer.moveTo(tester.getCenter(find.byType(SignButton)));
    await tester.pump(const Duration(milliseconds: 600));
    await tester.pumpAndSettle();
    await see(tester, 'hint');
    final box = tester.getRect(find.text('What it does in some words'));
    expect(find.byType(Hint), findsOneWidget);
    expect(box.right < 300 && box.bottom < 200, isTrue, reason: '$box');
    await pointer.removePointer();
  });
}
