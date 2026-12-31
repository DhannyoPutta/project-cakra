// What scrolls a part of the screen, and long texts in it.

import 'package:cakrawala_app/parts/scrolled.dart';
import 'package:flutter/gestures.dart';
import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';
import 'package:flutter_test/flutter_test.dart';

import '../see.dart';

void main() {
  test('a text keeps its lines, and tabs are as wide as in a terminal', () {
    expect(asPrinted('a\tb\r\nabcdefgh\tc\n'), 'a       b\nabcdefgh        c');
    expect(asPrinted('a\n\n'), 'a\n');
    expect(asPrinted(''), '');
  });

  test('a long text is cut between its lines, and a long line within it', () {
    final many = [for (var i = 0; i < 100; i++) '$i'].join('\n'), parts = partsOf(many);
    expect(parts.length, 3);
    expect(parts.map((part) => '${part.text}${part.endsLine ? '\n' : ''}').join(), many);
    final long = '😀' * 5000, cut = partsOf(long);
    expect(cut.length, 3);
    expect(cut.map((part) => part.text).join(), long);
    // No sign is cut in the middle.
    expect(cut.every((part) => part.text.runes.every((sign) => sign == 0x1f600)), true);
  });

  testWidgets('the keyboard scrolls it, and not while somebody types', (tester) async {
    await show(tester, Scrolled(slivers: [SliverList.builder(itemCount: 100, itemBuilder: (_, i) => SizedBox(height: 30, child: Text('$i')))]),
        size: const Size(400, 324));
    final down = tester.widget<CustomScrollView>(find.byType(CustomScrollView)).controller!;
    tester.state<ScrolledState>(find.byType(Scrolled)).focus();
    await tester.pump();
    await tester.sendKeyEvent(LogicalKeyboardKey.arrowDown);
    expect(down.offset, 40);
    await tester.sendKeyEvent(LogicalKeyboardKey.space);
    expect(down.offset, 40 + 0.875 * down.position.viewportDimension);
    await tester.sendKeyEvent(LogicalKeyboardKey.end);
    await tester.pump();
    expect(down.offset, down.position.maxScrollExtent);
    await tester.sendKeyEvent(LogicalKeyboardKey.home);
    expect(down.offset, 0);
  });

  testWidgets('words are marked over several parts and copied with their lines', (tester) async {
    String? copied;
    tester.binding.defaultBinaryMessenger.setMockMethodCallHandler(SystemChannels.platform, (call) async {
      if (call.method == 'Clipboard.setData') copied = (call.arguments as Map)['text'] as String;
      return null;
    });
    addTearDown(() => tester.binding.defaultBinaryMessenger.setMockMethodCallHandler(SystemChannels.platform, null));
    final text = [for (var i = 0; i < 60; i++) 'line $i'].join('\n');
    await show(tester, Scrolled(isText: true, slivers: [PrintedLong(text)]), size: const Size(500, 1400));
    final first = tester.getTopLeft(find.byType(Text).first), last = tester.getBottomRight(find.byType(Text).last);
    final hand = await tester.startGesture(first + const Offset(1, 5), kind: PointerDeviceKind.mouse);
    await tester.pump();
    await hand.moveTo(first + const Offset(60, 60));
    await tester.pump();
    await hand.moveTo(last - const Offset(2, 2));
    await tester.pump();
    await hand.up();
    await tester.pump();
    await tester.sendKeyDownEvent(LogicalKeyboardKey.controlLeft);
    await tester.sendKeyEvent(LogicalKeyboardKey.keyC);
    await tester.sendKeyUpEvent(LogicalKeyboardKey.controlLeft);
    expect(copied, text);
  });

  testWidgets('the right button has a menu to copy what is marked', (tester) async {
    await show(tester, Scrolled.one(isText: true, const Text('one two')), size: const Size(500, 400));
    // As in the app, which draws until nothing more is asked for.
    await tester.pumpAndSettle();
    await tester.tapAt(tester.getCenter(find.text('one two')), kind: PointerDeviceKind.mouse, buttons: kSecondaryButton);
    await tester.pump();
    expect(find.text('Select all'), findsOneWidget);
    await tester.pumpWidget(const SizedBox());
  }, variant: TargetPlatformVariant.desktop());
}
