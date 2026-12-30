// The settings of a step, and colours.

import 'package:cakrawala_app/parts/list.dart';
import 'package:cakrawala_app/parts/press.dart';
import 'package:cakrawala_app/parts/swatches.dart';
import 'package:cakrawala_app/parts/value.dart';
import 'package:cakrawala_app/state.dart';
import 'package:flutter/gestures.dart';
import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';
import 'package:flutter_test/flutter_test.dart';

import '../see.dart';

Knob knob(String takes, String? value, String? usual, {List<String>? options, bool canGoBack = true}) => Knob({
  'name': 'days', 'takes': takes, 'value': value, 'usual': usual, 'options': options, 'is_set': value != usual, 'can_go_back': canGoBack, 'is_extra': false,
});

Finder says(String about) => find.byWidgetPredicate((one) => one is Press && one.about == about);
final typed = find.byType(EditableText);

void main() {
  /// What was turned to. The value stays as it is, as while the engine has not answered.
  late List<String?> turned;
  Future<void> open(WidgetTester tester, Knob knob) async {
    turned = [];
    await show(tester, Align(alignment: Alignment.topLeft, child: SizedBox(width: 260, child: KnobLine(knob: knob, width: 120, turn: turned.add))));
  }

  Future<void> type(WidgetTester tester, String text) async {
    tester.testTextInput.enterText(text);
    await tester.pump();
    await tester.pump();
  }

  Future<void> key(WidgetTester tester, LogicalKeyboardKey key) async {
    await tester.sendKeyEvent(key);
    await tester.pump();
    await tester.pump();
  }

  Future<void> tap(WidgetTester tester, Finder what) async {
    await tester.tap(what, kind: PointerDeviceKind.mouse);
    await tester.pump(const Duration(milliseconds: 400));
    await tester.pump();
  }

  testWidgets('a number counts with Enter, and Escape takes back what was typed', (tester) async {
    await open(tester, knob('whole', '14', '7'));
    await tap(tester, typed);
    await type(tester, '20');
    expect(turned, isEmpty);
    await key(tester, LogicalKeyboardKey.escape);
    expect((find.text('14').evaluate().length, turned.length), (1, 0));
    await type(tester, '20');
    await key(tester, LogicalKeyboardKey.enter);
    expect(turned, ['20']);
    // The same value once more is none.
    await type(tester, '14');
    await key(tester, LogicalKeyboardKey.enter);
    expect(turned, ['20']);
    // Without a number, it is again what the code says.
    await type(tester, '');
    await key(tester, LogicalKeyboardKey.enter);
    expect(turned, ['20', null]);
  });

  testWidgets('a number counts when one goes somewhere else', (tester) async {
    await open(tester, knob('whole', '14', '7'));
    await tap(tester, typed);
    await type(tester, '9');
    await key(tester, LogicalKeyboardKey.tab);
    expect(turned, ['9']);
  });

  testWidgets('a number goes with the arrows and with the keys, ten at once with Shift', (tester) async {
    await open(tester, knob('whole', '14', '7'));
    await tap(tester, says('Less days'));
    await tap(tester, says('More days'));
    expect(turned, ['13', '15']);
    await tap(tester, typed);
    await key(tester, LogicalKeyboardKey.arrowUp);
    await tester.sendKeyDownEvent(LogicalKeyboardKey.shiftLeft);
    await key(tester, LogicalKeyboardKey.arrowDown);
    await tester.sendKeyUpEvent(LogicalKeyboardKey.shiftLeft);
    expect(turned, ['13', '15', '15', '4']);
  });

  testWidgets('a text can be empty, but not where the code has nothing', (tester) async {
    await open(tester, knob('text', 'a', 'b'));
    await tap(tester, typed);
    await type(tester, '');
    await key(tester, LogicalKeyboardKey.enter);
    expect(turned, ['']);
    await open(tester, knob('text', 'a', null));
    await tap(tester, typed);
    await type(tester, '');
    await key(tester, LogicalKeyboardKey.enter);
    expect(turned, [null]);
  });

  testWidgets('a switch and one of a few turn at once', (tester) async {
    await open(tester, knob('switch', 'true', 'true'));
    await tap(tester, says('Value of days'));
    expect(turned, ['false']);
    // A real option can have the same words as the one for nothing.
    await open(tester, knob('one_of', 'mean', null, options: ['mean', 'not set']));
    await tap(tester, find.byType(PickList));
    final lines = find.descendant(of: find.byType(Lined), matching: find.text('not set'));
    expect(lines, findsNWidgets(2));
    await tap(tester, lines.last);
    await tap(tester, find.byType(PickList));
    await tap(tester, find.descendant(of: find.byType(Lined), matching: find.text('not set')).first);
    expect(turned, ['not set', null]);
  });

  testWidgets('colours go with the pointer and the keys, and an own one can be typed or picked', (tester) async {
    var colour = 'Coal';
    await show(tester, StatefulBuilder(builder: (context, set) => Align(alignment: Alignment.topLeft, child: Swatches(
      words: 'Background', all: const [('Coal', Color(0xff181818)), ('Night', Color(0xff0c0c0c)), ('Slate', Color(0xff303030))], value: colour,
      onPick: (now) => set(() => colour = now),
    ))));
    final squares = find.byType(CustomPaint).hitTestable();
    expect(squares, findsWidgets);
    await tester.tapAt(tester.getTopLeft(find.byType(Swatches)) + const Offset(8 + 32 + 12, 4 + 12), kind: PointerDeviceKind.mouse);
    await tester.pump();
    expect(colour, 'Night');
    await key(tester, LogicalKeyboardKey.arrowRight);
    expect(colour, 'Slate');
    await tap(tester, says('Own colour'));
    // It begins with the colour that shows now, and nothing was chosen by opening it.
    expect((tester.widget<EditableText>(typed).controller.text, colour), ('#303030', 'Slate'));
    await tap(tester, typed);
    await type(tester, '#3a6e');
    expect(colour, 'Slate');
    await type(tester, '#3a6ea5');
    expect(colour, '#3a6ea5');
    final box = tester.getRect(find.byWidgetPredicate((one) => one is CustomPaint && one.size == const Size(200, 120)));
    await tester.tapAt(box.topRight + const Offset(-0.01, 0.01), kind: PointerDeviceKind.mouse);
    await tester.pump();
    expect(HSVColor.fromColor(Color(int.parse('ff${colour.substring(1)}', radix: 16))).saturation, 1);
    // Black still knows which colour it comes from.
    final blue = HSVColor.fromColor(Color(int.parse('ff${colour.substring(1)}', radix: 16))).hue;
    await tester.tapAt(box.bottomRight - const Offset(0.01, 0.01), kind: PointerDeviceKind.mouse);
    await tester.pump();
    expect(colour, '#000000');
    await tester.tapAt(box.topRight + const Offset(-0.01, 0.01), kind: PointerDeviceKind.mouse);
    await tester.pump();
    expect(HSVColor.fromColor(Color(int.parse('ff${colour.substring(1)}', radix: 16))).hue, closeTo(blue, 1.5));
  });
}
