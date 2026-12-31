// The row at the top as the bar of the window: where somebody can take it, and its buttons.

import 'dart:async';

import 'package:cakrawala_app/core/launch.dart';
import 'package:cakrawala_app/parts/above.dart';
import 'package:cakrawala_app/parts/press.dart';
import 'package:cakrawala_app/projects.dart';
import 'package:cakrawala_app/system/larger.dart';
import 'package:cakrawala_app/tabs/tab_row.dart';
import 'package:cakrawala_app/tabs/window_row.dart';
import 'package:flutter/foundation.dart';
import 'package:flutter/gestures.dart';
import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';
import 'package:flutter_test/flutter_test.dart';

import '../running.dart';
import '../see.dart';
import '../whole.dart';

void main() {
  /// Nothing that somebody can press moves the window.
  void isApart(WidgetTester tester, Running app) {
    expect(app.fake.free, isNotEmpty);
    final free = [for (final one in app.fake.free) one.deflate(0.01)];
    for (final press in find.byType(Press).evaluate()) {
      final place = seenOf(press.renderObject! as RenderBox);
      expect(free.where(place.overlaps), isEmpty, reason: '$place');
    }
  }

  testWidgets('the window can be taken where the row is free, and not on a tab or a button', (tester) async {
    final app = Running(tester), waiting = Completer<Core>();
    app.starts.add(() => waiting.future);
    await app.start();
    await see(tester, 'window starting');
    isApart(tester, app);
    bool isFree(double x, double y) => app.fake.free.any((one) => one.contains(Offset(x, y)));
    expect([isFree(700, 25), isFree(700, 60)], [true, false]);
    waiting.complete(app.made());
    await settle(tester);
    isApart(tester, app);

    app.core.door.say('row', rowOf([tabOf(1, 'cafe'), tabOf(2, 'taxi')]));
    await settle(tester);
    app.core.door.say('state', cafeWith());
    await settle(tester);
    await see(tester, 'window row');
    isApart(tester, app);
    final tab = tester.getRect(find.text('cafe').first);
    expect([isFree(700, 25), isFree(20, 30), isFree(tab.center.dx, 4), isFree(tab.center.dx, tab.center.dy)], [true, true, true, false]);

    app.core.door.say('row', rowOf([for (var i = 1; i <= 30; i++) tabOf(i, 'project number $i')]));
    await settle(tester);
    isApart(tester, app);
    final row = tester.getRect(find.byType(TabRow));
    expect([for (final one in app.fake.free) if (one.top == row.top && one.left > row.left + 100) one.width], [48], reason: 'some of it is always free');
  });

  testWidgets('with two projects side by side or a message above them, there is one logo and one place for the buttons', (tester) async {
    final app = Running(tester);
    await app.open();
    final tab = await tester.startGesture(tester.getCenter(find.text('taxi').first));
    await tab.moveTo(const Offset(1200, 400));
    await tab.up();
    await settle(tester);
    expect(find.byType(TabRow), findsNWidgets(2));
    await see(tester, 'window two sides');
    void isWhole() {
      isApart(tester, app);
      expect(find.byType(Dial), findsOne);
      final buttons = tester.getRect(find.byType(WindowButtons)).deflate(0.01);
      for (final press in find.descendant(of: find.byType(Projects), matching: find.byType(Press)).evaluate()) {
        expect(seenOf(press.renderObject! as RenderBox).overlaps(buttons), isFalse);
      }
    }

    isWhole();
    app.core.die();
    app.core.door.end();
    await settle(tester);
    await see(tester, 'window message');
    isWhole();
    await app.close();
  });

  testWidgets('the buttons are in the corner, with names, and work with the keyboard', (tester) async {
    final app = Running(tester);
    await app.open();
    final reader = tester.ensureSemantics();
    expect(tester.getRect(find.bySemanticsLabel('Close')), const Rect.fromLTRB(1394, 0, 1440, 34));
    expect(app.fake.full, const Rect.fromLTRB(1348, 0, 1394, 34));
    for (final (words, asked) in [('Minimize', 'minimize'), ('Maximize', 'full'), ('Close', 'close')]) {
      expect(tester.getSemantics(find.bySemanticsLabel(words)), isSemantics(label: words, isButton: true, hasTapAction: true, isFocusable: true));
      await tester.tap(find.bySemanticsLabel(words));
      expect(app.fake.asked.last, asked);
    }
    app.fake.isFull.value = true;
    await settle(tester);
    expect(find.bySemanticsLabel('Maximize'), findsNothing);
    await tester.sendKeyEvent(LogicalKeyboardKey.tab);
    final said = <String>[];
    for (var i = 0; i < 12 && said.lastOrNull != 'Close'; i++) {
      await tester.sendKeyEvent(LogicalKeyboardKey.tab);
      await tester.pump();
      if (FocusManager.instance.primaryFocus?.context?.findAncestorWidgetOfExactType<Press>() case final press?) said.add('${press.about ?? press.hint}');
    }
    expect(said.sublist(said.length - 4), ['How the board looks', 'Minimize', 'Restore', 'Close']);
    await see(tester, 'window ring');
    app.fake.asked.clear();
    await tester.sendKeyEvent(LogicalKeyboardKey.enter);
    expect(app.fake.asked, ['close']);
    reader.dispose();
  });

  testWidgets('a click on them leaves the keyboard where somebody types', (tester) async {
    final app = Running(tester);
    await app.open();
    final node = FocusNode();
    addTearDown(node.dispose);
    await show(tester, Column(children: [Focus(focusNode: node, child: const Text('here')), const WindowButtons()]));
    node.requestFocus();
    await tester.pump();
    await tester.tap(find.bySemanticsLabel('Maximize'));
    await tester.pump();
    expect(node.hasPrimaryFocus, isTrue);
  });

  testWidgets('closing is red under the pointer, with a sign that can be seen on it', (tester) async {
    // As on a computer. A test is a phone otherwise, and that has nothing under the pointer.
    FocusManager.instance.highlightStrategy = FocusHighlightStrategy.alwaysTraditional;
    for (final theme in ['dark', 'light']) {
      await show(tester, const Align(alignment: Alignment.topRight, child: WindowButtons()), theme: theme);
      final mouse = await tester.createGesture(kind: PointerDeviceKind.mouse);
      await mouse.addPointer(location: Offset.zero);
      await mouse.moveTo(tester.getCenter(find.bySemanticsLabel('Close')));
      await tester.pumpAndSettle();
      await see(tester, 'window closing $theme');
      final colours = await coloursIn(tester, tester.getRect(find.bySemanticsLabel('Close')));
      expect(colours, contains(const Color(0xffc42b1c)));
      expect(colours.where((one) => one.computeLuminance() > 0.8), isNotEmpty, reason: 'the sign');
      await mouse.removePointer();
    }
  });

  testWidgets('on a mac, its round buttons stay and the row begins beside them', (tester) async {
    debugDefaultTargetPlatformOverride = TargetPlatform.macOS;
    final app = Running(tester);
    await app.open();
    // For the settings and the look.
    expect(find.byType(WindowButton), findsNWidgets(2));
    expect(tester.getRect(find.byType(WindowButton).last).right, 1440);
    double left() => tester.getRect(find.byType(Dial)).left;
    expect(left(), 78);
    // They do not grow with the rest.
    larger.value = 1.25;
    await tester.pump();
    expect(left() * 1.25, 78);
    larger.value = 1;
    app.fake.isFull.value = true;
    await tester.pump();
    expect(left(), 16);
    debugDefaultTargetPlatformOverride = null;
  });
}
