// Small windows, toasts, questions, and what is held with the pointer.

import 'package:cakrawala_app/hold.dart';
import 'package:cakrawala_app/look/theme.dart';
import 'package:cakrawala_app/parts/button.dart';
import 'package:cakrawala_app/parts/field.dart';
import 'package:cakrawala_app/parts/list.dart';
import 'package:cakrawala_app/parts/menu.dart';
import 'package:cakrawala_app/parts/popup.dart';
import 'package:cakrawala_app/parts/question.dart';
import 'package:cakrawala_app/parts/toast.dart';
import 'package:flutter/gestures.dart';
import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';
import 'package:flutter_test/flutter_test.dart';

import '../see.dart';

Future<void> key(WidgetTester tester, LogicalKeyboardKey key) async {
  await tester.sendKeyEvent(key);
  await tester.pump();
  await tester.pump();
}

Future<void> tap(WidgetTester tester, Finder what) async {
  await tester.tap(what, kind: PointerDeviceKind.mouse);
  await tester.pump();
  await tester.pump();
}

void main() {
  group('a small window', () {
    final opener = FocusNode();
    var isOpen = false, closed = 0, city = 'Milan', escaped = 0;
    tearDownAll(opener.dispose);

    Future<void> open(WidgetTester tester, {Offset? at, Alignment where = Alignment.topLeft}) async {
      (isOpen, closed, city, escaped) = (false, 0, 'Milan', 0);
      await show(tester, size: const Size(616, 416), Focus(
        canRequestFocus: false,
        onKeyEvent: (_, event) {
          if (event is KeyDownEvent && event.logicalKey == LogicalKeyboardKey.escape) escaped += 1;
          return KeyEventResult.ignored;
        },
        child: StatefulBuilder(builder: (context, set) => Stack(children: [
          Align(alignment: where, child: Popup(
            title: 'Looks', opener: opener, at: at, isOpen: isOpen, onClose: () => set(() => (isOpen, closed) = (false, closed + 1)),
            children: [PickList(words: 'City', value: city, all: const [Choice('Milan'), Choice('Rome')], onPick: (now) => set(() => city = now)),
              Item('A line', onPress: () {})],
            child: Button('Open', focus: opener, isOpen: isOpen, onPress: () => set(() => isOpen = !isOpen)),
          )),
          Align(alignment: Alignment.bottomLeft, child: Button('Elsewhere', onPress: () {})),
        ])),
      ));
      await tap(tester, find.text('Open'));
      expect(find.text('Looks'), findsOneWidget);
    }

    testWidgets('closes with Escape, and gives the keyboard back', (tester) async {
      await open(tester);
      await key(tester, LogicalKeyboardKey.escape);
      expect((find.text('Looks').evaluate().length, closed, escaped, opener.hasPrimaryFocus), (0, 1, 0, true));
      await key(tester, LogicalKeyboardKey.escape);
      expect(escaped, 1);
    });

    testWidgets('closes with a click elsewhere, once with a click on what opened it, and not with one inside', (tester) async {
      await open(tester);
      await tap(tester, find.text('Looks'));
      expect((isOpen, closed), (true, 0));
      await tap(tester, find.text('Open'));
      expect((isOpen, closed), (false, 0));
      await tap(tester, find.text('Open'));
      await tap(tester, find.text('Elsewhere'));
      expect((isOpen, closed), (false, 1));
    });

    testWidgets('stays while a list in it is open, and Escape closes one after the other', (tester) async {
      await open(tester);
      await tap(tester, find.text('Milan'));
      await tap(tester, find.descendant(of: find.byType(Lined), matching: find.text('Rome')));
      expect((city, isOpen, closed), ('Rome', true, 0));
      await tap(tester, find.text('Rome'));
      expect(find.byType(Lined), findsOneWidget);
      await key(tester, LogicalKeyboardKey.escape);
      expect((find.byType(Lined).evaluate().length, isOpen), (0, true));
      await key(tester, LogicalKeyboardKey.escape);
      expect((isOpen, escaped), (false, 0));
    });

    testWidgets('opens below what opened it, or at a point, and never goes over the edge', (tester) async {
      Rect box() => tester.getRect(find.ancestor(of: find.text('Looks'), matching: find.byType(OwnScroll)));
      await open(tester);
      expect(box().top, closeTo(tester.getRect(find.widgetWithText(Button, 'Open')).bottom + 4, 2));
      await open(tester, where: Alignment.bottomRight);
      expect([box().right <= 616 - Gaps.l, box().bottom <= 416 - Gaps.l, box().left >= 0, box().top >= 0], everyElement(true));
      await open(tester, at: const Offset(100, 90));
      expect((box().left, box().top), (101, 91));
      await open(tester, at: const Offset(600, 400));
      expect([box().right <= 616 - Gaps.l, box().bottom <= 416 - Gaps.l], everyElement(true));
    });

    testWidgets('closes when the keyboard goes elsewhere, and not if it comes back at once', (tester) async {
      await open(tester);
      final inside = Focus.of(tester.element(find.text('Milan')));
      opener.nextFocus();
      inside.requestFocus();
      await tester.pump();
      await tester.pump();
      expect((isOpen, closed), (true, 0));
      Focus.of(tester.element(find.text('Elsewhere'))).requestFocus();
      await tester.pump();
      await tester.pump();
      expect((isOpen, closed), (false, 1));
    });

    testWidgets('goes away with what it belongs to', (tester) async {
      await open(tester);
      await show(tester, const SizedBox());
      await tester.pump();
      expect(find.text('Looks'), findsNothing);
      expect(tester.takeException(), null);
    });
  });

  group('a hold', () {
    late Hold hold;
    late List<String> heard;
    Future<void> open(WidgetTester tester) async {
      hold = Hold();
      heard = [];
      await show(tester, Align(alignment: Alignment.topLeft, child: Listener(
        onPointerDown: (event) => hold.begin(event, move: (_) => heard.add('move'), drop: () => heard.add('drop'), end: () => heard.add('end')),
        child: GestureDetector(onTap: () => heard.add('click'), child: const SizedBox(width: 100, height: 100, child: ColoredBox(color: Color(0xff000000)))),
      )));
    }

    testWidgets('that hardly moves is a click', (tester) async {
      await open(tester);
      final hand = await tester.startGesture(const Offset(50, 50), kind: PointerDeviceKind.mouse);
      await hand.moveBy(const Offset(0, 0.5));
      expect(hold.isHeld, true);
      await hand.up();
      expect(heard, ['move', 'drop', 'end', 'click']);
      expect(hold.isHeld, false);
    });

    testWidgets('that went far is no click, also if it is let go where it began', (tester) async {
      await open(tester);
      final hand = await tester.startGesture(const Offset(50, 50), kind: PointerDeviceKind.mouse);
      await hand.moveBy(const Offset(20, 0));
      await hand.moveBy(const Offset(-20, 0));
      await hand.up();
      expect(heard, ['move', 'move', 'drop', 'end']);
    });

    testWidgets('is taken back with Escape, and is no click then', (tester) async {
      await open(tester);
      final hand = await tester.startGesture(const Offset(50, 50), kind: PointerDeviceKind.mouse);
      await hand.moveBy(const Offset(20, 0));
      await key(tester, LogicalKeyboardKey.escape);
      await hand.moveBy(const Offset(20, 0));
      await hand.up();
      expect(heard, ['move', 'end']);
    });

    testWidgets('that is left calls nobody', (tester) async {
      await open(tester);
      final hand = await tester.startGesture(const Offset(50, 50), kind: PointerDeviceKind.mouse);
      hold.dispose();
      await hand.moveBy(const Offset(20, 0));
      await hand.up();
      expect(heard, isNot(contains('end')));
      expect(hold.isHeld, false);
    });
  });

  group('a toast', () {
    late Toasts toasts;
    setUp(() => toasts = Toasts());
    tearDown(() => toasts.dispose());

    testWidgets('goes away after a moment, and a new one begins again', (tester) async {
      await show(tester, Toast(toasts));
      toasts.say('Saved `visits`.');
      await tester.pump();
      expect(find.text('Saved visits.', findRichText: true), findsOneWidget);
      await tester.pump(const Duration(seconds: 5));
      toasts.say('Saved.');
      await tester.pump(const Duration(seconds: 5));
      expect(find.text('Saved.'), findsOneWidget);
      await tester.pump(const Duration(seconds: 2));
      expect(find.text('Saved.'), findsNothing);
    });

    testWidgets('a name out of a project is shown as it is', (tester) async {
      await show(tester, Toast(toasts));
      toasts.sayOf([(text: 'Removed ', isName: false), (text: 'a `b` c', isName: true)]);
      await tester.pump();
      expect(find.text('Removed a `b` c', findRichText: true), findsOneWidget);
      toasts.close();
      await tester.pump();
    });

    testWidgets('one that offers something waits while somebody is on it, and gives the keyboard back', (tester) async {
      var undone = 0;
      final before = FocusNode();
      addTearDown(before.dispose);
      await show(tester, Stack(children: [
        TextField(words: 'Name', value: '', focus: before, isFirst: true, onType: (_) {}), Positioned.fill(child: Toast(toasts)),
      ]));
      Offer offer() => (words: 'Undo', act: () => undone += 1);
      toasts.say('Removed.', offer: offer());
      await tester.pump();
      final mouse = await tester.createGesture(kind: PointerDeviceKind.mouse);
      await mouse.addPointer(location: Offset.zero);
      await mouse.moveTo(tester.getCenter(find.text('Removed.')));
      await tester.pump(const Duration(seconds: 20));
      expect(find.text('Removed.'), findsOneWidget);
      await mouse.moveTo(Offset.zero);
      await tester.pump(const Duration(seconds: 7));
      expect(find.text('Removed.'), findsOneWidget);
      await tester.pump(const Duration(seconds: 2));
      expect(find.text('Removed.'), findsNothing);

      toasts.say('Removed.', offer: offer());
      await tester.pump();
      await key(tester, LogicalKeyboardKey.tab);
      await tester.pump(const Duration(seconds: 20));
      expect(find.text('Removed.'), findsOneWidget);
      await key(tester, LogicalKeyboardKey.enter);
      expect((undone, find.text('Removed.').evaluate().length, before.hasPrimaryFocus), (1, 0, true));
    });
  });

  testWidgets('a question says so if the keyboard has nowhere to go back to', (tester) async {
    var nowhere = 0;
    Widget page({required bool isAsking}) => isAsking
        ? Question(about: 'Before it goes', title: 'Remove it?', onLeave: () {}, onNowhere: () => nowhere += 1, acts: [Button('Remove', onPress: () {})],
          children: const [])
        : const Text('nothing');
    await show(tester, page(isAsking: true));
    await tester.pump();
    await show(tester, page(isAsking: false));
    await tester.pump();
    expect(nowhere, 1);
  });

  testWidgets('a long question scrolls with the keys, and its buttons stay in sight', (tester) async {
    await show(tester, size: const Size(416, 316), Question(
      about: 'What it does', title: 'Trust it?', isLong: true, onLeave: () {}, acts: [Button('Trust', onPress: () {})],
      children: [for (var i = 0; i < 40; i++) Text('line $i')],
    ));
    expect(tester.takeException(), null);
    expect(tester.getRect(find.widgetWithText(Button, 'Trust')).bottom, lessThanOrEqualTo(316));
    await key(tester, LogicalKeyboardKey.tab);
    await key(tester, LogicalKeyboardKey.end);
    expect(find.text('line 39').hitTestable(), findsOneWidget);
  });

  testWidgets('a new question is ready only after a moment', (tester) async {
    Widget page(String what) => Ready(what: what, builder: (_, isReady) => Text('$isReady'));
    await show(tester, page('one'));
    expect(find.text('false'), findsOneWidget);
    await tester.pump(const Duration(milliseconds: 601));
    expect(find.text('true'), findsOneWidget);
    await show(tester, page('two'));
    expect(find.text('false'), findsOneWidget);
    await tester.pump(const Duration(milliseconds: 601));
    expect(find.text('true'), findsOneWidget);
  });
}
