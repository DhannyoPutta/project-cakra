// The areas next to the cards: how large they are, which tabs stand where, and whether they are
// there at all. The same steps as in the browser tests of the page.

import 'package:cakrawala_app/hold.dart';
import 'package:cakrawala_app/panel/areas.dart';
import 'package:cakrawala_app/panel/room.dart';
import 'package:cakrawala_app/panel/step_panel.dart';
import 'package:cakrawala_app/parts/field.dart';
import 'package:cakrawala_app/parts/popup.dart';
import 'package:cakrawala_app/parts/press.dart';
import 'package:cakrawala_app/parts/tabs.dart';
import 'package:flutter/gestures.dart';
import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';
import 'package:flutter_test/flutter_test.dart';

import '../see.dart';
import 'screen.dart';

const rest = 'Scratchpad Views History Proposals Terminal';
const alone = '*Result Code Setup Output Why Story $rest';

final cards = find.byKey(const ValueKey('the cards')), line = find.byWidgetPredicate((one) => one.runtimeType.toString() == '_Line');

/// `end` happens before it is let go.
Future<void> drag(WidgetTester tester, Offset from, Offset to, [Future<void> Function(TestGesture hand)? end]) async {
  final hand = await tester.startGesture(from, kind: PointerDeviceKind.mouse);
  await hand.moveTo(Offset.lerp(from, to, 0.5)!);
  await hand.moveTo(to);
  await tester.pump();
  await end?.call(hand);
  await hand.up();
  await wait(tester);
}

Future<void> key(WidgetTester tester, LogicalKeyboardKey key) async {
  await tester.sendKeyEvent(key);
  await wait(tester);
}

String? withKeyboard() => FocusManager.instance.primaryFocus?.context?.findAncestorWidgetOfExactType<Press>()?.about;

void main() {
  testWidgets('the line below the cards can be dragged and moved with the keyboard', (tester) async {
    final screen = Screen();
    await showScreen(tester, screen);
    final before = tester.getSize(find.byType(StepPanel)).height, high = tester.getSize(cards).height;
    expect(high * 2, closeTo(before * 3, 6));
    screen.built = 0;
    await drag(tester, tester.getCenter(line), tester.getCenter(line) - const Offset(0, 90));
    expect(tester.getSize(find.byType(StepPanel)).height, before + 90);
    expect(tester.getSize(cards).height, high - 90);
    // What is in an area only gets another size.
    expect(screen.built, 0);
    await key(tester, LogicalKeyboardKey.arrowDown);
    expect(tester.getSize(find.byType(StepPanel)).height, before + 70);
    // The cards keep some room, and so do the tabs.
    await drag(tester, tester.getCenter(line), Offset(tester.getCenter(line).dx, 5));
    expect(tester.getSize(cards).height, 172);
    await drag(tester, tester.getCenter(line), Offset(tester.getCenter(line).dx, 895));
    expect(tester.getSize(find.byType(StepPanel)).height, 110);
    // The usual size again.
    await tester.tap(line);
    await tester.pump(const Duration(milliseconds: 80));
    await tester.tap(line);
    await wait(tester);
    expect(tester.getSize(find.byType(StepPanel)).height, before);
  });

  testWidgets('a tab can stand anywhere, and Escape takes it back', (tester) async {
    final screen = Screen(), view = await showScreen(tester, screen);
    final area = tester.getRect(find.byType(StepPanel)), toLeft = Offset(area.left + 60, area.center.dy);
    Offset tab(String name) => tester.getCenter(tabOf(name));
    screen.built = 0;
    await drag(tester, tab('Code'), toLeft, (_) async {
      expect(find.descendant(of: find.byType(Target), matching: find.text('On the left')), findsOne);
      expect(find.descendant(of: find.byType(InHand), matching: find.text('Code')), findsOne);
      await key(tester, LogicalKeyboardKey.escape);
      expect(find.byType(Target), findsNothing);
      expect(find.byType(InHand), findsNothing);
    });
    // While something is only held, no area is built again.
    expect(screen.built, 0);
    // A small movement is only a click.
    await drag(tester, tab('Setup'), tab('Setup') + const Offset(3, 3));
    expect(tabsNow(tester), 'Result Code *Setup Output Why Story $rest');
    await tap(tester, tabOf('Result'));

    await drag(tester, tab('Code'), toLeft);
    expect(tabsNow(tester), '*Code | *Result Setup Output Why Story $rest');
    expect(withKeyboard(), 'Code');
    await drag(tester, tab('Setup'), tab('Code') + const Offset(90, 0));
    expect(tabsNow(tester), 'Code *Setup | *Result Output Why Story $rest');
    await tap(tester, tabOf('Code'));

    // A drag that was taken back or goes nowhere is no click on the tab either.
    for (final isBack in [true, false]) {
      await drag(tester, tab('Setup'), tab('Setup') + const Offset(20, 0), (hand) async {
        expect(find.byType(InHand), findsOne);
        if (isBack) await key(tester, LogicalKeyboardKey.escape);
        await hand.moveTo(tab('Setup') + const Offset(2, 0));
      });
      expect(tabsNow(tester), '*Code Setup | *Result Output Why Story $rest');
    }

    // What was typed and not sent yet comes along, also when another tab of the area leaves.
    await tester.enterText(find.byWidgetPredicate((one) => one is TextField && one.words == 'Code of daily'), 'half');
    await wait(tester);
    Finder half() => find.byWidgetPredicate((one) => one is TextField && one.value == 'half');
    final right = tester.getRect(find.byType(StepPanel).last);
    await drag(tester, tab('Setup'), Offset(right.right - 200, right.top + 10));
    expect(tabsNow(tester), '*Code | Result *Setup Output Why Story $rest');
    expect(half(), findsOne);
    await tap(tester, tabOf('Result'));
    await drag(tester, tab('Code'), Offset(right.center.dx, right.bottom - 5));
    expect(half(), findsOne);
    await drag(tester, tab('Code'), Offset(area.right - 200, tab('Result').dy));
    expect(tabsNow(tester), 'Result *Code Setup Output Why Story $rest');
    expect(half(), findsOne);

    // Data has no code, but its other tabs are there.
    view.again(() => screen.step = 'sales');
    await wait(tester);
    expect(tabsNow(tester), '*Result Setup Story $rest');

    // The whole row at once, to the right of the cards.
    final row = tester.getRect(find.byType(Bar)), board = tester.getRect(cards);
    await drag(tester, row.centerRight - const Offset(250, 0), Offset(board.right - 20, board.center.dy));
    expect(tester.getSize(cards).width, lessThan(900));
    expect(tester.getTopLeft(find.byType(StepPanel)).dy, tester.getTopLeft(cards).dy);
  });

  testWidgets('the line between two areas moves only them', (tester) async {
    final first = Arrangement.of(moved(usual(), ['Code'], (at: 'Result', side: 'left')), isHidden: false), screen = Screen(first: first);
    await showScreen(tester, screen);
    final before = tester.getSize(find.byType(StepPanel).first), high = tester.getSize(cards);
    final between = line.evaluate().map((one) => tester.getRect(find.byElementPredicate((other) => other == one))).firstWhere((box) => box.height > box.width);
    await drag(tester, between.center, between.center - const Offset(80, 0));
    expect(tester.getSize(find.byType(StepPanel).first).width, before.width - 80);
    expect(tester.getSize(cards), high);
    // The core keeps it, but only once nothing moves any more.
    expect(screen.door.paths.where((path) => path == '/api/areas'), hasLength(1));
  });

  testWidgets('the areas can be arranged without a mouse', (tester) async {
    await showScreen(tester, Screen());
    await tap(tester, tabOf('Result'));
    await key(tester, LogicalKeyboardKey.arrowRight);
    expect(withKeyboard(), 'Code');
    Future<void> open(String tab) async {
      tester.widget<Press>(press('Move $tab')).focus!.requestFocus();
      await tester.pump();
      await key(tester, LogicalKeyboardKey.enter);
      expect(find.byType(Popup), findsOne);
    }

    await open('Code');
    // Everything is where it was at first.
    expect(find.text('Put everything back'), findsNothing);
    await key(tester, LogicalKeyboardKey.escape);
    expect(find.byType(Popup), findsNothing);
    expect(withKeyboard(), 'Move Code');
    await open('Code');
    await tap(tester, press('On the left').first);
    expect(tabsNow(tester), '*Code | *Result Setup Output Why Story $rest');
    expect(withKeyboard(), 'Code');
    await open('Result');
    await tap(tester, find.text('Together with Code'));
    expect(tabsNow(tester), '*Result Code | *Setup Output Why Story $rest');
    await open('Setup');
    await tap(tester, find.text('Put everything back'));
    expect(find.byType(StepPanel), findsOne);
    expect(withKeyboard(), 'Setup');

    // The button closes it too.
    for (final isThere in [true, false, true, false]) {
      await tap(tester, press('Move Result'));
      expect(find.byType(Popup), isThere ? findsOne : findsNothing);
    }

    // The other button of the mouse opens it for any tab, and a click elsewhere closes it.
    await tester.tap(tabOf('Why'), buttons: kSecondaryButton, kind: PointerDeviceKind.mouse);
    await wait(tester);
    expect(find.text('Move Why'), findsOne);
    await tester.tapAt(tester.getCenter(cards));
    await wait(tester);
    expect(find.byType(Popup), findsNothing);
    await tap(tester, press('Move to the right'));
    expect(tester.getTopLeft(find.byType(StepPanel)).dx, greaterThan(700));
    await tap(tester, press('Move to the bottom'));
    expect(tester.getTopLeft(find.byType(StepPanel)).dx, tester.getTopLeft(cards).dx);
    expect(tabsNow(tester), alone);
  });

  testWidgets('the areas can be hidden and come back', (tester) async {
    final screen = Screen(), view = await showScreen(tester, screen);
    final high = tester.getSize(cards).height;
    await tap(tester, tabOf('Code'));
    await key(tester, LogicalKeyboardKey.keyP);
    // The keyboard was on something that is gone.
    expect(withKeyboard(), 'Show (P)');
    expect(tester.getSize(cards).height, greaterThan(high + 200));
    expect(tester.getSize(find.byType(StepPanel)).height, 38);
    // Another card is named, and the areas stay hidden.
    view.again(() => screen.step = 'sales');
    await wait(tester);
    expect(find.descendant(of: find.byType(Name), matching: find.text('sales')), findsOne);
    expect(screen.arranging.isHidden, true);
    await tester.tapAt(tester.getCenter(find.byType(Bar)));
    await wait(tester);
    expect(screen.arranging.isHidden, false);
    await tap(tester, press('Hide (P)'));
    expect(screen.arranging.isHidden, true);
    await tap(tester, press('Show (P)'));
    expect(screen.arranging.isHidden, false);
    // In a field it is a letter.
    view.again(() => screen.step = 'daily');
    await wait(tester);
    await tester.tap(find.byType(TextField));
    await wait(tester);
    await key(tester, LogicalKeyboardKey.keyP);
    expect(screen.arranging.isHidden, false);
  });

  testWidgets('two projects that show hide their areas together', (tester) async {
    final screen = Screen(), other = Screen();
    addTearDown(screen.dispose);
    addTearDown(other.dispose);
    // Both use the first one, as in the app.
    final second = _Shared(other, screen);
    await show(tester, Row(children: [Expanded(child: ScreenView(screen)), Expanded(child: ScreenView(second))]));
    await key(tester, LogicalKeyboardKey.keyP);
    expect(screen.arranging.isHidden, true);
    await key(tester, LogicalKeyboardKey.keyP);
    expect(screen.arranging.isHidden, false);
  });

  testWidgets('a question shows although the areas are hidden', (tester) async {
    final screen = Screen(first: Arrangement.of(usual(), isHidden: true)), view = await showScreen(tester, screen);
    expect(tester.getSize(find.byType(StepPanel)).height, 38);
    view.again(() => screen.question = const Text('May it run?'));
    await wait(tester);
    expect(tester.getSize(find.text('May it run?')).height, greaterThan(200));
    // It cannot be hidden, or the run would wait for an answer that nobody sees.
    await key(tester, LogicalKeyboardKey.keyP);
    expect(find.text('May it run?'), findsOne);
    view.again(() => screen.question = null);
    await wait(tester);
    expect(tester.getSize(find.byType(StepPanel)).height, 38);
  });

  testWidgets('less room is only a part of what the areas need', (tester) async {
    await showScreen(tester, Screen(), size: const Size(700, 300));
    expect(tester.getSize(cards).height + 12 + tester.getSize(find.byType(StepPanel)).height, lowest);
    expect(tester.takeException(), null);
  });

  test('the row of a project without cards stays where it is', () {
    final bar = BarOf.ofProjectOnly();
    expect(bar.tabs, ofProject);
    expect(bar.focusOf('Views'), same(bar.focusOf('Views')));
    bar.dispose();
  });
}

class _Shared extends Screen {
  _Shared(Screen own, this._first) : super(state: own.state);
  final Screen _first;

  @override
  // ignore: overridden_fields
  late final arranging = _first.arranging;
}
