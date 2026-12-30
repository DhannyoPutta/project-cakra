import 'package:cakrawala_app/parts/button.dart';
import 'package:cakrawala_app/parts/frame.dart';
import 'package:cakrawala_app/parts/list.dart';
import 'package:cakrawala_app/parts/question.dart';
import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';
import 'package:flutter_test/flutter_test.dart';

import '../see.dart';
import 'gallery.dart';

const _tall = Size(1116, 1976);

void main() {
  for (final theme in ['dark', 'light']) {
    testWidgets('every part, $theme', (tester) async {
      debugDisableShadows = false;
      await show(tester, const SingleChildScrollView(child: Gallery()), size: _tall, theme: theme);
      expect(tester.takeException(), null);
      await see(tester, 'all-$theme');
      await tester.tap(find.byWidgetPredicate((one) => one is PickList && one.words == 'Colour'));
      await tester.pump();
      await see(tester, 'list-$theme');
      await tester.sendKeyEvent(LogicalKeyboardKey.escape);
      await tester.pump();
      await tester.tap(find.byWidgetPredicate((one) => one is PickList && one.words == 'Many'));
      await tester.pump();
      await see(tester, 'many-$theme');
      await tester.sendKeyEvent(LogicalKeyboardKey.escape);
      await tester.pump();
      await tester.tap(find.byWidgetPredicate((one) => one is SignButton && one.words == 'More'));
      await tester.pump();
      await tester.pump();
      await see(tester, 'menu-$theme');
      await tester.sendKeyEvent(LogicalKeyboardKey.escape);
      await tester.pump();
      await tester.tap(find.byWidgetPredicate((one) => one is Frame).first);
      await tester.pump();
      tester.testTextInput.enterText('visits');
      await tester.pump();
      await tester.sendKeyDownEvent(LogicalKeyboardKey.shift);
      await tester.sendKeyEvent(LogicalKeyboardKey.arrowLeft);
      await tester.sendKeyEvent(LogicalKeyboardKey.arrowLeft);
      await tester.sendKeyUpEvent(LogicalKeyboardKey.shift);
      await tester.pump();
      await see(tester, 'field-$theme');
      await tester.tap(find.text('Read all'));
      await tester.pump();
      expect(find.byType(Question), findsOneWidget);
      await see(tester, 'question-$theme');
      expect(tester.takeException(), null);
      debugDisableShadows = true;
    });
  }
}
