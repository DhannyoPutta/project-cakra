// What is typed into.

import 'package:cakrawala_app/canvas/new_card.dart';
import 'package:cakrawala_app/parts/field.dart';
import 'package:cakrawala_app/parts/list.dart';
import 'package:cakrawala_app/parts/menu.dart';
import 'package:cakrawala_app/parts/press.dart';
import 'package:flutter/gestures.dart';
import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';
import 'package:flutter_test/flutter_test.dart';

import '../see.dart';

/// Keeps what is typed, as a screen does.
class Kept extends StatefulWidget {
  const Kept(this.first, {super.key, required this.builder});
  final String first;
  final Widget Function(String now, ValueChanged<String> set) builder;

  @override
  State<Kept> createState() => KeptState();
}

class KeptState extends State<Kept> {
  late String now = widget.first;

  @override
  Widget build(BuildContext context) => widget.builder(now, (next) => setState(() => now = next));
}

final typed = find.byType(EditableText);
String now(WidgetTester tester) => tester.state<KeptState>(find.byType(Kept)).now;
TextEditingController text(WidgetTester tester) => tester.widget<EditableText>(typed.first).controller;

Future<void> key(WidgetTester tester, LogicalKeyboardKey key, {LogicalKeyboardKey? on}) async {
  if (on != null) await tester.sendKeyDownEvent(on);
  await tester.sendKeyEvent(key);
  if (on != null) await tester.sendKeyUpEvent(on);
  await tester.pump();
  await tester.pump();
}

Future<void> tap(WidgetTester tester, Finder what, {int buttons = kPrimaryButton}) async {
  await tester.tap(what, buttons: buttons, kind: PointerDeviceKind.mouse);
  await tester.pump(const Duration(milliseconds: 400));
  await tester.pump();
}

/// The board runs on computers, where Ctrl does what it does there.
final linux = TargetPlatformVariant.only(TargetPlatform.linux);

void main() {
  /// What was copied.
  String? copied;
  setUp(() {
    copied = null;
    TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger.setMockMethodCallHandler(SystemChannels.platform, (call) async {
      if (call.method == 'Clipboard.setData') copied = (call.arguments as Map)['text'] as String;
      if (call.method == 'Clipboard.getData') return {'text': copied};
      if (call.method == 'Clipboard.hasStrings') return {'value': copied != null};
      return null;
    });
  });

  testWidgets('Ctrl+Z takes back what was typed, and brings it again', (tester) async {
    await show(tester, Kept('one', builder: (now, set) => TextField(words: 'Name', value: now, onType: set)));
    await tap(tester, typed);
    await tester.pump(const Duration(seconds: 1));
    tester.testTextInput.enterText('one two');
    await tester.pump(const Duration(seconds: 1));
    expect(now(tester), 'one two');
    await key(tester, LogicalKeyboardKey.keyZ, on: LogicalKeyboardKey.control);
    expect(now(tester), 'one');
    await tester.sendKeyDownEvent(LogicalKeyboardKey.shift);
    await key(tester, LogicalKeyboardKey.keyZ, on: LogicalKeyboardKey.control);
    await tester.sendKeyUpEvent(LogicalKeyboardKey.shift);
    expect(now(tester), 'one two');
  }, variant: linux);

  testWidgets('what nobody takes goes back, and what somebody changes shows', (tester) async {
    await show(tester, Column(children: [
      TextField(words: 'Stays', value: 'same', onType: (_) {}),
      Kept('', builder: (now, set) => TextField(words: 'Large', value: now, onType: (text) => set(text.toUpperCase()))),
    ]));
    await tap(tester, typed.first);
    tester.testTextInput.enterText('other');
    await tester.pump();
    await tester.pump();
    expect(text(tester).text, 'same');
    await tap(tester, typed.last);
    tester.testTextInput.enterText('abc');
    await tester.pump();
    expect(find.text('ABC'), findsOneWidget);
  });

  testWidgets('Tab marks what is there, and Enter leaves the keyboard where it is', (tester) async {
    var entered = 0;
    final first = FocusNode(), second = FocusNode();
    addTearDown(first.dispose);
    addTearDown(second.dispose);
    await show(tester, Column(children: [
      TextField(words: 'One', value: 'first', focus: first, isFirst: true, onEnter: () => entered += 1, onType: (_) {}),
      TextField(words: 'Two', value: 'second', focus: second, onType: (_) {}),
    ]));
    expect(first.hasPrimaryFocus, true);
    await key(tester, LogicalKeyboardKey.enter);
    await tester.testTextInput.receiveAction(TextInputAction.done);
    await tester.pump();
    expect((entered, first.hasPrimaryFocus), (1, true));
    await key(tester, LogicalKeyboardKey.tab);
    expect(second.hasPrimaryFocus, true);
    final marked = tester.widget<EditableText>(typed.last).controller.selection;
    expect((marked.start, marked.end), (0, 6));
    // Only the field with the keyboard shows it.
    expect([for (final one in tester.widgetList<EditableText>(typed)) one.selectionColor != null], [false, true]);
  }, variant: linux);

  testWidgets('a click marks everything only where that is asked for', (tester) async {
    await show(tester, Column(children: [
      TextField(words: 'Plain', value: 'some words', onType: (_) {}), TextField(words: 'Picked', value: 'some words', isPicked: true, onType: (_) {}),
    ]));
    TextSelection marked(Finder what) => tester.widget<EditableText>(what).controller.selection;
    await tap(tester, typed.first);
    expect(marked(typed.first).isCollapsed, true);
    await tap(tester, typed.last);
    expect((marked(typed.last).start, marked(typed.last).end), (0, 10));
    // The second click puts the cursor somewhere.
    await tap(tester, typed.last);
    expect(marked(typed.last).isCollapsed, true);
  }, variant: linux);

  testWidgets('the right button has cut, copy, paste and select all, and the field keeps the keyboard', (tester) async {
    await show(tester, Center(child: Kept('one', builder: (now, set) => TextField(words: 'Name', value: now, onType: set))));
    await tap(tester, typed, buttons: kSecondaryButton);
    Finder line(String words) => find.widgetWithText(ItemFace, words);
    expect([for (final one in tester.widgetList<ItemFace>(find.byType(ItemFace))) (one.words, one.isOff)],
      [('Cut', true), ('Copy', true), ('Paste', false), ('Select all', false)]);
    // One that is off does nothing, and the menu stays.
    await tap(tester, line('Copy'));
    expect((copied, line('Copy').evaluate().length), (null, 1));
    await tap(tester, line('Select all'));
    expect(find.byType(ItemFace), findsNothing);
    expect(tester.widget<EditableText>(typed).focusNode.hasPrimaryFocus, true);
    expect((text(tester).selection.start, text(tester).selection.end), (0, 3));
    // On what is marked, it stays marked.
    await tap(tester, typed, buttons: kSecondaryButton);
    // The keys go through the menu too.
    await key(tester, LogicalKeyboardKey.arrowDown);
    await key(tester, LogicalKeyboardKey.enter);
    expect((copied, now(tester)), ('one', ''));
    await tap(tester, typed, buttons: kSecondaryButton);
    await tap(tester, line('Paste'));
    expect(now(tester), 'one');
    // Escape and a click elsewhere close it and nothing else.
    await tap(tester, typed, buttons: kSecondaryButton);
    await key(tester, LogicalKeyboardKey.escape);
    expect(find.byType(ItemFace), findsNothing);
    await tap(tester, typed, buttons: kSecondaryButton);
    await tester.tapAt(const Offset(20, 20));
    await tester.pump();
    expect(find.byType(ItemFace), findsNothing);
  }, variant: linux);

  testWidgets('keys belong to the signs that are put together, until they are', (tester) async {
    var entered = 0, escaped = 0;
    await show(tester, Kept('', builder: (now, set) => TextField(words: 'Name', value: now, onType: set, onEnter: () => entered += 1,
      onEscape: () => escaped += 1)));
    await tap(tester, typed);
    tester.testTextInput.updateEditingValue(const TextEditingValue(text: 'ni', selection: TextSelection.collapsed(offset: 2),
      composing: TextRange(start: 0, end: 2)));
    await tester.pump();
    await key(tester, LogicalKeyboardKey.enter);
    await key(tester, LogicalKeyboardKey.escape);
    expect((now(tester), entered, escaped), ('ni', 0, 0));
    tester.testTextInput.updateEditingValue(const TextEditingValue(text: '你', selection: TextSelection.collapsed(offset: 1)));
    await tester.pump();
    await key(tester, LogicalKeyboardKey.enter);
    await key(tester, LogicalKeyboardKey.escape);
    expect((now(tester), entered, escaped), ('你', 1, 1));
  });

  testWidgets('Escape empties a search first, and then goes on', (tester) async {
    var escaped = 0;
    await show(tester, Focus(
      canRequestFocus: false,
      onKeyEvent: (_, event) {
        if (event is KeyDownEvent && event.logicalKey == LogicalKeyboardKey.escape) escaped += 1;
        return KeyEventResult.ignored;
      },
      child: Kept('abc', builder: (now, set) => TextField(words: 'Search', isSearch: true, value: now, onType: set)),
    ));
    await tap(tester, typed);
    await key(tester, LogicalKeyboardKey.escape);
    expect((now(tester), escaped), ('', 0));
    await key(tester, LogicalKeyboardKey.escape);
    expect(escaped, 1);
  });

  testWidgets('offers show while one types, and can be taken', (tester) async {
    await show(tester, Kept('', builder: (now, set) => TextField(words: 'Unit', value: now, offers: const ['minutes', 'hours', 'months'], onType: set)));
    await tap(tester, typed);
    expect(find.byType(Lined), findsNothing);
    tester.testTextInput.enterText('m');
    await tester.pump();
    expect([for (final one in tester.widget<Lined>(find.byType(Lined)).all) one.value], ['minutes', 'months']);
    // Without a line, Enter takes none.
    await key(tester, LogicalKeyboardKey.enter);
    expect(now(tester), 'm');
    await key(tester, LogicalKeyboardKey.arrowDown);
    await key(tester, LogicalKeyboardKey.arrowDown);
    await key(tester, LogicalKeyboardKey.enter);
    expect((now(tester), find.byType(Lined).evaluate().length), ('months', 0));
    tester.testTextInput.enterText('h');
    await tester.pump();
    await tap(tester, find.descendant(of: find.byType(Lined), matching: find.text('hours')));
    expect((now(tester), find.byType(Lined).evaluate().length), ('hours', 0));
    expect(tester.widget<EditableText>(typed).focusNode.hasPrimaryFocus, true);
  });

  test('numbers in words, and words in numbers', () {
    expect([for (final one in ['14', ' 1.5 ', '-3', '.5', '2.', '1e3', '0.30000000000000004']) numberIn(one)], [14, 1.5, -3, 0.5, 2, 1000, 0.3]);
    expect([for (final one in ['', '-', '.', 'ten', '1e', '1 2', '0x10', 'Infinity', 'NaN', '1e999']) numberIn(one)], everyElement(isNull));
    expect([for (final one in <num>[14, 14.0, 0.5, -2.0]) numberWords(one)], ['14', '14', '0.5', '-2']);
  });

  testWidgets('a number goes with the arrow keys, in clean steps, and half a number waits', (tester) async {
    num? value = 0.1;
    var empties = 0;
    await show(tester, StatefulBuilder(builder: (context, set) => NumberField(
      words: 'Rate', value: value, step: 0.1, from: -1, to: 1, onType: (next) => set(() => value = next), onEmpty: () => set(() {
        empties += 1;
        value = null;
      }),
    )));
    await tap(tester, typed);
    await key(tester, LogicalKeyboardKey.arrowUp);
    await key(tester, LogicalKeyboardKey.arrowUp);
    expect((value, text(tester).text), (0.3, '0.3'));
    tester.testTextInput.enterText('-');
    await tester.pump();
    await tester.pump();
    expect((value, text(tester).text, empties), (0.3, '-', 0));
    tester.testTextInput.enterText('');
    await tester.pump();
    expect((value, empties), (null, 1));
    // The first press shows where it begins.
    await key(tester, LogicalKeyboardKey.arrowUp);
    expect(value, -1);
    // Other letters do not arrive.
    tester.testTextInput.enterText('0x5');
    await tester.pump();
    expect(value, 1);
  });

  testWidgets('a long field keeps its lines, and its edge can be pulled', (tester) async {
    await show(tester, Align(alignment: Alignment.topLeft, child: Kept('', builder: (now, set) => LongField(words: 'Why', value: now, onType: set))));
    final box = find.byType(LongField), high = tester.getSize(box).height;
    await tap(tester, typed);
    tester.testTextInput.enterText('one\ntwo');
    await tester.pump();
    expect(now(tester), 'one\ntwo');
    await tester.dragFrom(tester.getBottomRight(box) - const Offset(6, 6), const Offset(0, 60), kind: PointerDeviceKind.mouse);
    await tester.pump();
    expect(tester.getSize(box).height, closeTo(high + 60, 3));
    await tester.dragFrom(tester.getBottomRight(box) - const Offset(6, 6), const Offset(0, -400), kind: PointerDeviceKind.mouse);
    await tester.pump();
    expect(tester.getSize(box).height, 30);
  });

  testWidgets('only the keyboard shows a ring, and the first one gets the keyboard also from something else', (tester) async {
    Widget page({required bool isMore}) => Column(children: [
      TextField(words: 'Name', value: '', isFirst: true, onType: (_) {}),
      Press(about: 'One', builder: (_, now) => Text('ring ${now.isFocused}'), onPress: () {}),
      if (isMore) Press(isFirst: true, builder: (_, now) => Text('first ${now.hasFocus}'), onPress: () {}),
    ]);
    await show(tester, page(isMore: false));
    await tap(tester, find.textContaining('ring'));
    expect(find.text('ring false'), findsOneWidget);
    await key(tester, LogicalKeyboardKey.tab);
    await key(tester, LogicalKeyboardKey.tab);
    expect(find.text('ring true'), findsOneWidget);
    await show(tester, page(isMore: true));
    await tester.pump();
    expect(find.text('first true'), findsOneWidget);
  });

  // Keys can come before the ones ahead of them are drawn, on a slow computer. So nothing here waits
  // for a frame between them.
  testWidgets('a name is right as soon as it is typed, so that the next letter finds it so', (tester) async {
    await show(tester, Kept('', builder: (now, set) => NameField(value: now, onType: set)));
    await tap(tester, typed);
    tester.testTextInput.enterText('A b');
    expect((text(tester).value.text, text(tester).selection.extentOffset, tester.testTextInput.editingState!['text']), ('a_b', 3, 'a_b'));
    tester.testTextInput.updateEditingValue(const TextEditingValue(text: 'a_ Cb', selection: TextSelection.collapsed(offset: 4)));
    expect((text(tester).value.text, text(tester).selection.extentOffset, now(tester)), ('a__cb', 4, 'a__cb'));
    tester.testTextInput.updateEditingValue(const TextEditingValue(text: '1a__cb', selection: TextSelection.collapsed(offset: 1)));
    expect((text(tester).value.text, text(tester).selection.extentOffset), ('a__cb', 0));
  });

  testWidgets('an accent in a name can be put together, and only then becomes a line', (tester) async {
    await show(tester, Kept('ab', builder: (now, set) => NameField(value: now, onType: set)));
    await tap(tester, typed);
    const half = TextEditingValue(text: 'ab´', selection: TextSelection.collapsed(offset: 3), composing: TextRange(start: 2, end: 3));
    tester.testTextInput.updateEditingValue(half);
    await tester.pump();
    await tester.pump();
    expect((text(tester).value, now(tester)), (half, 'ab_'));
    tester.testTextInput.updateEditingValue(const TextEditingValue(text: 'abé', selection: TextSelection.collapsed(offset: 3)));
    await tester.pump();
    expect((text(tester).text, now(tester)), ('ab_', 'ab_'));
  });

  testWidgets('End goes behind letters that are not drawn yet', (tester) async {
    await show(tester, Kept('ac', builder: (now, set) => TextField(words: 'Name', value: now, onType: set)));
    await tap(tester, typed);
    tester.testTextInput.updateEditingValue(const TextEditingValue(text: 'abc', selection: TextSelection.collapsed(offset: 2)));
    await tester.sendKeyEvent(LogicalKeyboardKey.end);
    expect(text(tester).selection.extentOffset, 3);
  }, variant: linux);

  testWidgets('an arrow up or down takes no letter with it that is not drawn yet', (tester) async {
    await show(tester, Kept('ab\ncd', builder: (now, set) => LongField(words: 'Name', value: now, onType: set)));
    await tap(tester, typed);
    tester.testTextInput.updateEditingValue(const TextEditingValue(text: 'abx\ncd', selection: TextSelection.collapsed(offset: 3)));
    await tester.sendKeyEvent(LogicalKeyboardKey.arrowDown);
    expect((text(tester).text, text(tester).selection.extentOffset), ('abx\ncd', 6));
    await tester.pump();
    expect(now(tester), 'abx\ncd');
  }, variant: linux);

  testWidgets('an arrow counts on from the number that was just typed', (tester) async {
    num now = 1;
    await show(tester, StatefulBuilder(builder: (context, set) => NumberField(words: 'Rows', from: 0, to: 100, value: now, onType: (next) => set(() => now = next))));
    await tap(tester, typed);
    tester.testTextInput.enterText('12');
    await tester.sendKeyEvent(LogicalKeyboardKey.arrowUp);
    expect(now, 13);
    await tester.pump();
    tester.testTextInput.enterText('500');
    await tester.sendKeyEvent(LogicalKeyboardKey.arrowDown);
    expect(now, 99);
  });
}
