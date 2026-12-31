// The parts with the pointer and the keyboard, on the gallery.

import 'package:cakrawala_app/parts/button.dart';
import 'package:cakrawala_app/parts/calendar.dart';
import 'package:cakrawala_app/parts/choice.dart';
import 'package:cakrawala_app/parts/frame.dart';
import 'package:cakrawala_app/parts/list.dart';
import 'package:cakrawala_app/parts/menu.dart';
import 'package:cakrawala_app/parts/press.dart';
import 'package:cakrawala_app/parts/question.dart';
import 'package:cakrawala_app/parts/slider.dart';
import 'package:cakrawala_app/parts/tabs.dart';
import 'package:cakrawala_app/parts/typing.dart';
import 'package:flutter/gestures.dart';
import 'package:flutter/rendering.dart' show SemanticsValidationResult;
import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';
import 'package:flutter_test/flutter_test.dart';

import '../see.dart';
import 'gallery.dart';

/// Tall enough that everything shows. Only the tests of what is long need less.
const _tall = Size(1116, 2100);

Finder list(String words) => find.byWidgetPredicate((one) => one is PickList && one.words == words);
Finder field(String words) => find.byWidgetPredicate((one) => one is Typing && one.words == words);
Finder says(String about) => find.byWidgetPredicate((one) => one is Press && one.about == about);
Finder inside(Type type, Finder what) => find.descendant(of: find.byType(type), matching: what);

/// The lines of the open list.
final lines = find.byType(Lined);

/// What the one that has the keyboard says about itself.
String? here() {
  String? words;
  FocusManager.instance.primaryFocus?.context?.visitAncestorElements((element) {
    if (element.widget case Press(:final about?) || Typing(words: final about)) words = about;
    return words == null;
  });
  return words;
}

void main() {
  Future<GalleryState> open(WidgetTester tester, {Size size = _tall}) async {
    await show(tester, const SingleChildScrollView(child: Gallery()), size: size);
    return tester.state<GalleryState>(find.byType(Gallery));
  }

  Future<void> tap(WidgetTester tester, Finder what) async {
    await tester.tap(what);
    await tester.pump();
    await tester.pump();
  }

  Future<void> key(WidgetTester tester, LogicalKeyboardKey key, [int times = 1]) async {
    for (var i = 0; i < times; i += 1) {
      await tester.sendKeyEvent(key);
      await tester.pump();
      await tester.pump();
    }
  }

  Future<void> focus(WidgetTester tester, Finder what) async {
    final nodes = find.descendant(of: what, matching: find.byWidgetPredicate((one) => one is Focus && (one.focusNode?.canRequestFocus ?? false)));
    tester.widget<Focus>(nodes.first).focusNode!.requestFocus();
    await tester.pump();
  }

  testWidgets('buttons say that they were pressed, and those that are off do nothing', (tester) async {
    final page = await open(tester);
    final buttons = find.byWidgetPredicate((one) => one is Button || one is SignButton);
    for (var i = 0; i < 14; i += 1) {
      await tester.tap(buttons.at(i));
      await tester.pump();
    }
    expect(page.pressed, ['main', 'plain', 'text', 'sign', 'low']);
    // One can still get there with the keyboard and hear what it is.
    await focus(tester, buttons.at(1));
    expect(here(), 'Run all');
    await key(tester, LogicalKeyboardKey.enter);
    expect(page.pressed, hasLength(5));
  });

  testWidgets('there are two heights, and buttons and fields share them', (tester) async {
    await open(tester);
    final all = find.byWidgetPredicate((one) => (one is Button && one.kind != 'text') || one is SignButton || (one is PickList && one.kind == 'field')
      || (one is Frame && !one.isLong) || one is OneOf);
    expect({for (final one in all.evaluate()) one.size!.height}, {24, 30});
  });

  testWidgets('a list works with the pointer', (tester) async {
    final page = await open(tester);
    await tap(tester, list('City'));
    await tap(tester, find.descendant(of: lines, matching: find.text('Rome')));
    expect(page.city, 'Rome');
    expect(lines, findsNothing);
    // A click elsewhere closes it and chooses nothing.
    await tap(tester, list('City'));
    expect(lines, findsWidgets);
    await tap(tester, field('Name'));
    expect(lines, findsNothing);
    expect(page.city, 'Rome');
    await tap(tester, list('Off list'));
    expect(lines, findsNothing);
  });

  testWidgets('a list works with the keyboard', (tester) async {
    final page = await open(tester);
    await focus(tester, list('City'));
    await key(tester, LogicalKeyboardKey.arrowDown);
    expect(lines, findsWidgets);
    await key(tester, LogicalKeyboardKey.arrowDown, 2);
    await key(tester, LogicalKeyboardKey.enter);
    expect(page.city, 'Osaka');
    // Escape closes only the list, and what it stands in never hears it.
    await key(tester, LogicalKeyboardKey.enter);
    await key(tester, LogicalKeyboardKey.end);
    await key(tester, LogicalKeyboardKey.escape);
    expect(lines, findsNothing);
    expect(page.city, 'Osaka');
    expect(page.pressed, isEmpty);
    await key(tester, LogicalKeyboardKey.escape);
    expect(page.pressed, ['escape']);
    // Letters go to the line that begins with them.
    await key(tester, LogicalKeyboardKey.keyR);
    await key(tester, LogicalKeyboardKey.keyO);
    expect(page.city, 'Rome');
  });

  testWidgets('a long list shows the line that is chosen, stays within the window, and keeps the wheel', (tester) async {
    await open(tester, size: const Size(1116, 900));
    await focus(tester, list('Many'));
    await tester.ensureVisible(list('Many'));
    await key(tester, LogicalKeyboardKey.enter);
    await key(tester, LogicalKeyboardKey.end);
    final all = tester.getRect(lines), last = tester.getRect(find.descendant(of: lines, matching: find.text('column_60')));
    expect(last.bottom, lessThanOrEqualTo(all.bottom));
    expect(all.bottom, lessThanOrEqualTo(900));
    expect(all.top, greaterThanOrEqualTo(0));

    final page = tester.state<ScrollableState>(find.byType(Scrollable).first).position, before = page.pixels;
    expect(page.maxScrollExtent, greaterThan(0));
    final mouse = TestPointer(1, PointerDeviceKind.mouse)..hover(all.topLeft + const Offset(20, 40));
    for (var i = 0; i < 3; i += 1) {
      await tester.sendEventToBinding(mouse.scroll(const Offset(0, 300)));
      await tester.pump(const Duration(milliseconds: 100));
    }
    expect(page.pixels, before);
    expect(lines, findsWidgets);
  });

  testWidgets('what is typed arrives, and a number stays between its ends', (tester) async {
    final page = await open(tester);
    await tap(tester, field('Name'));
    tester.testTextInput.enterText('visits');
    await tester.pump();
    expect(page.text, 'visits');
    await tap(tester, says('More: Days'));
    expect(page.days, 15);
    await tap(tester, field('Days'));
    tester.testTextInput.enterText('');
    await tester.pump();
    // Empty is no number yet, and the last one stays.
    expect(page.days, 15);
    tester.testTextInput.enterText('99');
    await tester.pump();
    expect(page.days, 20);
    await tap(tester, field('Name'));
    expect(find.descendant(of: field('Days'), matching: find.text('20')), findsOneWidget);
    expect(tester.widget<Press>(says('More: Days')).isOff, true);
  });

  testWidgets('a menu works with the keys, stays in its area, and gives the keyboard back', (tester) async {
    final page = await open(tester);
    final more = says('More'), menu = find.byType(OwnScroll);
    await tap(tester, more);
    final box = tester.getRect(menu), area = tester.getRect(find.byKey(const Key('area')));
    expect([box.left >= area.left, box.right <= area.right, box.top >= area.top, box.bottom <= area.bottom], everyElement(true));
    expect(here(), 'Change');
    // The line that has the keyboard is tinted, also when a click opened the menu.
    expect([for (final one in tester.widgetList<ItemFace>(find.byType(ItemFace))) one.isAt], [true, false, false, false]);
    await key(tester, LogicalKeyboardKey.arrowUp);
    expect(here(), 'Change');
    await key(tester, LogicalKeyboardKey.arrowDown, 2);
    // One that is off says so and does nothing.
    expect(here(), 'Paste');
    await key(tester, LogicalKeyboardKey.enter);
    expect(page.pressed, isEmpty);
    expect(menu, findsOneWidget);
    await key(tester, LogicalKeyboardKey.arrowDown);
    await key(tester, LogicalKeyboardKey.enter);
    expect((page.pressed, page.isMenu, here()), (['delete'], false, 'More').matching);
    // Escape closes only the menu, and what it stands in never hears it.
    await key(tester, LogicalKeyboardKey.enter);
    expect(menu, findsOneWidget);
    await key(tester, LogicalKeyboardKey.escape);
    expect((page.pressed, page.isMenu, here()), (['delete'], false, 'More').matching);
    // With the pointer: a line, the button again, and somewhere else.
    await tap(tester, more);
    await tap(tester, find.text('Copy'));
    expect(page.pressed, ['delete', 'copy']);
    expect(menu, findsNothing);
    await tap(tester, more);
    expect(menu, findsOneWidget);
    await tap(tester, more);
    expect(menu, findsNothing);
    await tap(tester, more);
    await tap(tester, field('Name'));
    expect(menu, findsNothing);
    expect(here(), 'Name');
  });

  testWidgets('one of a few, a tick and a switch work with the keyboard and the pointer', (tester) async {
    final page = await open(tester);
    final period = find.byType(OneOf<String>).first;
    await tap(tester, find.descendant(of: period, matching: find.text('Week')));
    await key(tester, LogicalKeyboardKey.arrowRight);
    expect(page.period, 'month');
    await tap(tester, find.descendant(of: period, matching: find.text('Day')));
    expect(page.period, 'day');
    // Two keys before the next frame are two steps.
    await tester.sendKeyEvent(LogicalKeyboardKey.arrowRight);
    await tester.sendKeyEvent(LogicalKeyboardKey.arrowRight);
    await tester.pump();
    expect(page.period, 'month');
    await tap(tester, find.text('Show the range'));
    expect(page.isTicked, true);
    await focus(tester, find.byType(Switch));
    await key(tester, LogicalKeyboardKey.space);
    expect(page.isOn, false);
  });

  testWidgets('a slider goes with the pointer and the keys, and the two ends of a range never cross', (tester) async {
    final page = await open(tester);
    Offset at(Finder what, double share) {
      // Without what is written beside it.
      final box = tester.getTopLeft(what) & Size(180, tester.getSize(what).height);
      return Offset(box.left + 8 + (box.width - 16) * share, box.center.dy);
    }

    Future<void> drag(Finder what, double from, double to) async {
      final start = at(what, from), end = at(what, to), hand = await tester.startGesture(start, kind: PointerDeviceKind.mouse);
      await hand.moveTo(Offset.lerp(start, end, 0.5)!);
      await tester.pump();
      await hand.moveTo(end);
      await tester.pump();
      await hand.up();
      await tester.pump();
    }

    final share = find.byType(Slider).first, age = find.byType(Range);
    expect(page.share, 62);
    await drag(share, 0.62, 0.25);
    expect(page.share, 25);
    await key(tester, LogicalKeyboardKey.arrowRight);
    expect(page.share, 26);
    // A click beside the handle brings it there.
    await tester.tapAt(at(share, 0.8), kind: PointerDeviceKind.mouse);
    await tester.pump();
    expect(page.share, 80);

    await drag(age, 0.2, 0.4);
    expect(page.age, (from: 40, to: 60));
    await drag(age, 0.4, 0.9);
    expect(page.age, (from: 60, to: 60));
    // On each other, both can still be moved.
    await drag(age, 0.6, 0.1);
    expect(page.age, (from: 10, to: 60));
    await drag(age, 0.6, 1);
    await drag(age, 0.1, 1);
    expect(page.age, (from: 100, to: 100));
    await drag(age, 1, 0.3);
    expect(page.age, (from: 30, to: 100));
    // A click between them brings the nearer one.
    await tester.tapAt(at(age, 0.8), kind: PointerDeviceKind.mouse);
    await tester.pump();
    expect(page.age, (from: 30, to: 80));
    await key(tester, LogicalKeyboardKey.arrowLeft);
    expect(page.age, (from: 30, to: 79));
    await drag(find.byType(Slider).last, 0.3, 0.9);
    expect(page.pressed, isEmpty);
  });

  testWidgets('a calendar takes a first and a last day', (tester) async {
    final page = await open(tester);
    Finder day(String words) => inside(Days, says(words));
    expect(inside(Days, find.text('January 2027')), findsOneWidget);
    await tap(tester, day('20 January 2027'));
    await tap(tester, day('22 January 2027'));
    expect(page.span, (from: '2027-01-20', to: '2027-01-22'));
    // The other end stays, also if the next one is before the first.
    await tap(tester, day('19 January 2027'));
    expect(page.span, (from: '2027-01-19', to: '2027-01-22'));
    await tap(tester, day('18 January 2027'));
    expect(page.span, (from: '2027-01-18', to: '2027-01-22'));
    await key(tester, LogicalKeyboardKey.arrowDown, 2);
    await key(tester, LogicalKeyboardKey.arrowRight);
    expect(here(), '2 February 2027');
    expect(inside(Days, find.text('February 2027')), findsOneWidget);
    await key(tester, LogicalKeyboardKey.enter);
    expect(page.span, (from: '2027-01-18', to: '2027-02-02'));
    // Only one of the days is in the way of whoever goes on with Tab.
    await key(tester, LogicalKeyboardKey.tab);
    expect(inside(Days, find.byWidgetPredicate((one) => one is Focus && one.focusNode?.hasPrimaryFocus == true)), findsNothing);
  });

  testWidgets('a list can add something, and a line that only says something is not chosen', (tester) async {
    final page = await open(tester);
    await tap(tester, list('Add an input'));
    await key(tester, LogicalKeyboardKey.end);
    await key(tester, LogicalKeyboardKey.enter);
    expect(page.pressed, isEmpty);
    await key(tester, LogicalKeyboardKey.arrowUp);
    await key(tester, LogicalKeyboardKey.enter);
    expect(page.pressed, ['added']);
  });

  testWidgets('the arrow keys go through the tabs, and round', (tester) async {
    final page = await open(tester);
    await tap(tester, inside(Tabs, find.text('Setup')));
    await key(tester, LogicalKeyboardKey.arrowRight);
    expect(page.tab, 2);
    await key(tester, LogicalKeyboardKey.arrowRight);
    expect((page.tab, here()), (0, 'Result'));
    expect(tester.getSize(find.byType(Bar)).height, 38);
  });

  testWidgets('a question takes the keyboard, no Enter answers it, and Escape leaves it', (tester) async {
    final page = await open(tester);
    await tap(tester, find.text('Read all'));
    await key(tester, LogicalKeyboardKey.enter);
    expect(page.pressed, isEmpty);
    expect(find.byType(Question), findsOneWidget);
    await key(tester, LogicalKeyboardKey.escape);
    expect(find.byType(Question), findsNothing);
    expect(here(), 'Read all');
  });

  testWidgets('a screen reader hears what each part is and how it stands', (tester) async {
    final hears = tester.ensureSemantics();
    await open(tester);
    final wrong = tester.getSemantics(find.descendant(of: field('Limit'), matching: find.byType(EditableText))).getSemanticsData();
    expect((wrong.hint, wrong.validationResult), ('This must be a number.', SemanticsValidationResult.invalid));
    expect(tester.getSemantics(inside(Slider, find.byWidgetPredicate((one) => one is Semantics
      && one.properties.slider == true)).first).getSemanticsData().value, '62%');
    expect(tester.getSemantics(find.text('All')), isSemantics(label: 'All', isCheckStateMixed: true, hasCheckedState: true));
    expect(tester.getSemantics(find.text('Ask before heavy steps')), isSemantics(hasToggledState: true, isToggled: true));
    expect(tester.getSemantics(inside(Tabs, find.text('Result'))), isSemantics(isSelected: true));
    // The line that is chosen now.
    await tap(tester, list('City'));
    await key(tester, LogicalKeyboardKey.arrowDown, 2);
    expect(tester.getSemantics(find.bySemanticsLabel('City')).getSemanticsData().value, 'Osaka');
    hears.dispose();
  });
}

extension on (List<String>, bool, String) {
  Matcher get matching => isA<(List<String>, bool, String?)>()
      .having((it) => it.$1, 'pressed', $1).having((it) => it.$2, 'is open', $2).having((it) => it.$3, 'has the keyboard', $3);
}
