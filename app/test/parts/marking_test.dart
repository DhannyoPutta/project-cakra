// Words that can be marked with the mouse and copied, and what stands among them.

import 'package:cakrawala_app/parts/button.dart';
import 'package:cakrawala_app/parts/field.dart';
import 'package:cakrawala_app/parts/marking.dart';
import 'package:cakrawala_app/parts/message.dart';
import 'package:cakrawala_app/parts/toast.dart';
import 'package:flutter/gestures.dart';
import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';
import 'package:flutter_test/flutter_test.dart';

import '../mark.dart';
import '../see.dart';
import '../system/fake.dart';

Widget column(List<Widget> children) => Column(crossAxisAlignment: CrossAxisAlignment.start, mainAxisSize: MainAxisSize.min, children: children);

void main() {
  testWidgets('words are marked over several lines and copied as they stand', (tester) async {
    final copied = clipboard(tester);
    await show(tester, Marking(child: column([
      const Row(children: [Text('cups'), SizedBox(width: 20), Text('12')]), const Text('milk'), const Text('\u2066שלום\u2069 tea'),
    ])));
    await mark(tester, find.text('cups'), find.textContaining('tea'));
    await copy(tester);
    // The signs around words from right to left are only for the screen.
    expect(copied(), 'cups 12\nmilk\nשלום tea');
  }, variant: TargetPlatformVariant.desktop());

  testWidgets('the middle button elsewhere gets what was marked last', (tester) async {
    final fake = useFakeSystem();
    await show(tester, Marking(child: column([const Text('milk'), const Text('tea')])));
    await tester.tap(find.text('milk'), kind: PointerDeviceKind.mouse);
    await tester.pump();
    expect(fake.isMarked, isNull);
    await mark(tester, find.text('milk'), find.text('tea'));
    expect(fake.isMarked, 'milk\ntea');
    await tester.tap(find.text('milk'), kind: PointerDeviceKind.mouse);
    await tester.pump(const Duration(milliseconds: 400));
    expect(fake.isMarked, 'milk\ntea');
  }, variant: TargetPlatformVariant.desktop());

  testWidgets('a double click marks a word, and the right button copies it', (tester) async {
    final copied = clipboard(tester);
    await show(tester, const Marking(child: Text('cakrawala run chart')));
    final at = tester.getTopLeft(find.byType(Text)) + const Offset(80, 8);
    await tester.tapAt(at, kind: PointerDeviceKind.mouse);
    await tester.pump(const Duration(milliseconds: 50));
    await tester.tapAt(at, kind: PointerDeviceKind.mouse);
    await tester.pump(const Duration(milliseconds: 400));
    await tester.tapAt(at, kind: PointerDeviceKind.mouse, buttons: kSecondaryButton);
    await tester.pump();
    await tester.tap(find.text('Copy'), kind: PointerDeviceKind.mouse);
    await tester.pump(const Duration(seconds: 1));
    expect(copied(), 'run');
  }, variant: TargetPlatformVariant.desktop());

  for (final (within, depth) in [('alone', 0), ('in one more', 1), ('in two more', 2), ('in three more', 3)]) {
    testWidgets('on a screen that stands still they can be marked at once, $within', (tester) async {
      Widget words = const Text('one two');
      for (var i = 0; i < depth; i++) {
        words = InLines(child: words);
      }
      await show(tester, const SizedBox());
      await tester.pumpAndSettle();
      await show(tester, Marking(child: words));
      // Only what somebody asked for is drawn, as in the app.
      while (tester.binding.hasScheduledFrame) {
        await tester.pump();
      }
      await tester.tapAt(tester.getTopLeft(find.text('one two')) + const Offset(5, 5), kind: PointerDeviceKind.mouse, buttons: kSecondaryButton);
      await tester.pump();
      expect(find.text('Select all'), findsOneWidget);
    }, variant: TargetPlatformVariant.only(TargetPlatform.linux));
  }

  testWidgets('a button among them is pressed also if the hand moves a bit, and its words are not copied', (tester) async {
    final copied = clipboard(tester);
    var pressed = 0;
    await show(tester, Marking(child: column([const Text('one'), Button('Undo', onPress: () => pressed++), const Text('two')])));
    final hand = await tester.startGesture(tester.getCenter(find.text('Undo')), kind: PointerDeviceKind.mouse);
    await tester.pump(const Duration(milliseconds: 200));
    await hand.moveBy(const Offset(4, 1));
    await hand.moveBy(const Offset(4, 1));
    await hand.up();
    await tester.pump();
    expect(pressed, 1);
    expect(FocusManager.instance.primaryFocus!.context!.findAncestorWidgetOfExactType<Button>(), isNotNull);
    await mark(tester, find.text('one'), find.text('two'));
    await copy(tester);
    expect((copied(), pressed), ('one\ntwo', 1));
  }, variant: TargetPlatformVariant.desktop());

  testWidgets('a field among them keeps the keyboard and its own menu while it is held', (tester) async {
    await show(tester, Marking(child: column([const Text('one'), TextField(words: 'Name', value: 'milk', onType: (_) {})])));
    for (final button in [kPrimaryButton, kSecondaryButton]) {
      final hand = await tester.startGesture(tester.getCenter(find.byType(EditableText)), kind: PointerDeviceKind.mouse, buttons: button);
      await tester.pump(const Duration(milliseconds: 300));
      expect(find.text('Select all'), findsNothing);
      await hand.up();
      await tester.pump();
      expect(tester.widget<EditableText>(find.byType(EditableText)).focusNode.hasPrimaryFocus, isTrue);
    }
    expect(find.text('Select all'), findsOneWidget);
    await tester.pumpWidget(const SizedBox());
    await tester.pump(const Duration(seconds: 1));
  }, variant: TargetPlatformVariant.desktop());

  testWidgets('the Tab key goes by it, and from a marked word on to what comes next', (tester) async {
    await show(tester, column([
      Button('First', onPress: () {}), const Marking(child: Text('one two')), Button('Last', onPress: () {}),
    ]));
    String now() => FocusManager.instance.primaryFocus!.context!.findAncestorWidgetOfExactType<Button>()?.words ?? '';
    await tester.sendKeyEvent(LogicalKeyboardKey.tab);
    expect(now(), 'First');
    await tester.sendKeyEvent(LogicalKeyboardKey.tab);
    expect(now(), 'Last');
    await tester.tapAt(tester.getTopLeft(find.text('one two')) + const Offset(4, 8), kind: PointerDeviceKind.mouse);
    await tester.pump(const Duration(milliseconds: 400));
    await tester.sendKeyEvent(LogicalKeyboardKey.tab);
    expect(now(), 'Last');
  }, variant: TargetPlatformVariant.desktop());

  testWidgets('a table among them keeps the keyboard, and what it says can be copied', (tester) async {
    final copied = clipboard(tester), focus = FocusNode();
    addTearDown(focus.dispose);
    await show(tester, Marking(child: OwnHands(hasWords: true, child: Listener(
      onPointerDown: (_) => focus.requestFocus(), child: Focus(focusNode: focus, child: column([const Text('12'), const Text('14')])),
    ))));
    await mark(tester, find.text('12'), find.text('14'));
    expect(focus.hasPrimaryFocus, isTrue);
    await copy(tester);
    expect(copied(), '12\n14');
  }, variant: TargetPlatformVariant.desktop());

  testWidgets('a hand that drags in a chart marks nothing around it', (tester) async {
    final copied = clipboard(tester);
    await show(tester, Marking(child: column([const Text('one'), const OwnHands(isDragged: true, child: SizedBox(width: 90, height: 40, child: ColoredBox(color: Color(0xff3b82f6)))), const Text('two')])));
    final hand = await tester.startGesture(const Offset(30, 50), kind: PointerDeviceKind.mouse);
    await tester.pump(const Duration(milliseconds: 300));
    await hand.moveBy(const Offset(9, 9));
    await hand.moveTo(tester.getBottomRight(find.text('two')));
    await hand.up();
    await copy(tester);
    expect(copied(), isNull);
  }, variant: TargetPlatformVariant.desktop());

  testWidgets('one within another is a part of it', (tester) async {
    final copied = clipboard(tester);
    await show(tester, Marking(child: column([const Text('one'), const Message(kind: 'note', child: Text('two')), const Text('three')])));
    await mark(tester, find.text('one'), find.text('three'));
    await copy(tester);
    expect(copied(), 'one\ntwo\nthree');
  }, variant: TargetPlatformVariant.desktop());

  testWidgets('a message can be copied, and a screen reader hears the same', (tester) async {
    final copied = clipboard(tester), handle = tester.ensureSemantics();
    var pressed = 0;
    await show(tester, Message(kind: 'wrong', isSaid: true, about: 'About', acts: [Button('Again', onPress: () => pressed++)], child: const Text('It broke in line 3.')));
    expect(tester.getSemantics(find.text('It broke in line 3.')), matchesSemantics(label: 'It broke in line 3.', isLiveRegion: true));
    await mark(tester, find.textContaining('It broke'), find.textContaining('It broke'));
    await copy(tester);
    expect(copied(), 'It broke in line 3.');
    await tester.tap(find.text('Again'), kind: PointerDeviceKind.mouse);
    expect(pressed, 1);
    handle.dispose();
  }, variant: TargetPlatformVariant.desktop());

  testWidgets('what a toast says can be copied, and it still goes away and gives the keyboard back', (tester) async {
    final copied = clipboard(tester), toasts = Toasts(), before = FocusNode();
    addTearDown(toasts.dispose);
    addTearDown(before.dispose);
    await show(tester, Stack(children: [Focus(focusNode: before, child: const SizedBox(width: 9, height: 9)), Positioned.fill(child: Toast(toasts))]));
    for (final (offer, waits) in [(null, 7), ((words: 'Undo', act: () {}), 9)]) {
      before.requestFocus();
      toasts.say('`daily` is saved', offer: offer);
      await tester.pump();
      await mark(tester, find.textContaining('is saved', findRichText: true), find.textContaining('is saved', findRichText: true));
      await copy(tester);
      expect(copied(), 'daily is saved');
      await tester.pump(Duration(seconds: waits));
      await tester.pump();
      expect((toasts.isEmpty, before.hasPrimaryFocus), (true, true));
    }
  }, variant: TargetPlatformVariant.desktop());
}
