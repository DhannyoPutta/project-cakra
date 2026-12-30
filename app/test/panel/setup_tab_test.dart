// What a step gets, gives and may do, changed by hand. The core is made up.

import 'package:cakrawala_app/core/door.dart';
import 'package:cakrawala_app/parts/choice.dart';
import 'package:cakrawala_app/parts/field.dart';
import 'package:cakrawala_app/parts/list.dart';
import 'package:cakrawala_app/parts/message.dart';
import 'package:cakrawala_app/parts/value.dart';
import 'package:cakrawala_app/state.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';

import '../cafe.dart';
import 'screen.dart';

Finder list(String words) => find.byWidgetPredicate((one) => one is PickList && one.words == words);

/// The Setup tab, and what it sent. `answer` is for the changes.
Future<(ScreenViewState, Screen, List<Json> sent)> setup(WidgetTester tester, String step, {Project? state, Object? Function(Json change)? answer}) async {
  final sent = <Json>[];
  final screen = Screen(step: step, state: state, answer: (asked) {
    if (!asked.path.endsWith('/change')) return usualAnswer(asked);
    final change = (asked.body! as Json)['change'] as Json;
    sent.add(change);
    return answer?.call(change) ?? {'undo': null};
  })..pick('Setup');
  return (await showScreen(tester, screen), screen, sent);
}

Future<void> enter(WidgetTester tester) async {
  await tester.sendKeyEvent(LogicalKeyboardKey.enter);
  await wait(tester);
}

void main() {
  testWidgets('a name is saved once, with enter or when one leaves its field', (tester) async {
    final (_, _, sent) = await setup(tester, 'forecast');
    expect(find.text('Saved'), findsOne);
    await tester.enterText(field('Name of the input'), 'cups');
    await tester.pump();
    expect(sent, isEmpty);
    await enter(tester);
    // The project says it a moment later, and until then it is not sent again.
    await tap(tester, tabOf('Setup'));
    expect(sent, [
      {'do': 'input', 'step': 'forecast', 'input': 'daily', 'name': 'cups', 'from': {'step': 'daily', 'result': 'output'}},
    ]);
    // Escape takes back what was typed.
    await tester.enterText(field('Name of the result').first, 'other');
    await tester.sendKeyEvent(LogicalKeyboardKey.escape);
    await wait(tester);
    expect(tester.widget<TextField>(field('Name of the result').first).value, 'busiest');
    expect(sent.length, 1);
  });

  testWidgets('what the project does not take stays, and is said', (tester) async {
    final (_, _, sent) = await setup(tester, 'forecast', answer: (_) => throw const Refusal('no', 'There is `cups` already'));
    await tester.enterText(field('Name of the result').first, 'cups');
    await enter(tester);
    expect(sent.single['do'], 'give');
    expect(tester.widget<Message>(find.byType(Message)).isSaid, true);
    expect(find.text('Not changed. There is `cups` already.'), findsOne);
    expect(tester.widget<TextField>(field('Name of the result').first).isWrong, true);
    expect(find.text('Saved'), findsNothing);
    // A tick goes back to what it was.
    await tap(tester, find.byWidgetPredicate((one) => one is Tick && one.words == 'use the network'));
    expect(sent.last, {'do': 'may', 'step': 'forecast', 'what': 'network', 'is_on': true});
    expect(tester.widget<Tick>(find.byWidgetPredicate((one) => one is Tick && one.words == 'use the network')).isOn, false);
  });

  testWidgets('results and settings are added with enter', (tester) async {
    final (_, _, sent) = await setup(tester, 'forecast');
    await tap(tester, press('Add a setting'));
    await tester.enterText(field('The new setting, such as days = 7'), 'city = Bandung = big');
    await enter(tester);
    expect(sent.last, {'do': 'set', 'step': 'forecast', 'setting': null, 'name': 'city', 'value': 'Bandung = big'});
    expect(find.text('Enter adds it'), findsNothing);
    await tap(tester, press('Add a result'));
    await tester.enterText(field('Name of the new result'), 'page');
    await enter(tester);
    expect(sent.last, {'do': 'give', 'step': 'forecast', 'result': null, 'name': 'page', 'kind': 'csv'});
    await tap(tester, press('Add a result'));
    await tester.sendKeyEvent(LogicalKeyboardKey.escape);
    await wait(tester);
    expect(field('Name of the new result'), findsNothing);
    expect(sent.length, 2);
  });

  testWidgets('the setup has all values that the code names, also those that no card shows', (tester) async {
    final state = cafeState();
    stepOf(state, 'forecast').json['setup'] = {
      'settings': [{'name': 'n1', 'value': '5'}, {'name': 'mine', 'value': 'x'}], 'may': null,
      'knobs': [
        for (var i = 1; i <= 13; i++)
          {'name': 'n$i', 'takes': 'whole', 'options': null, 'value': i == 1 ? '5' : '$i', 'usual': '$i', 'is_set': i == 1, 'can_go_back': true,
              'is_extra': false},
      ],
    };
    final (_, screen, _) = await setup(tester, 'forecast', state: state);
    expect(find.byType(Value), findsExactly(13));
    // One that the code names has the name that is there.
    expect([for (final one in tester.widgetList<TextField>(field('Name of the setting'))) one.value], ['mine']);
    await tap(tester, find.text('Put all back to what the code says'));
    expect(screen.turned, ['forecast n1 null']);
  });

  testWidgets('what others read is not deleted, but one gets to where it is read', (tester) async {
    final (view, screen, sent) = await setup(tester, 'daily');
    await tap(tester, find.text('Delete step'));
    expect(find.text('Keep it'), findsNothing);
    await tap(tester, find.text('Open the code of forecast'));
    expect(screen.opened, ['forecast Code']);
    expect(sent, isEmpty);
    // Nobody reads this one.
    view.again(() => screen.step = 'shopping');
    await wait(tester);
    await tap(tester, find.text('Delete step'));
    expect(find.text('Delete shopping from the project? nodes/shopping.sql stays where it is.', findRichText: true), findsOne);
    await enter(tester);
    expect(sent.single, {'do': 'delete', 'step': 'shopping'});
  });

  testWidgets('a step is renamed, and its part of the project file can be read', (tester) async {
    final (_, _, sent) = await setup(tester, 'daily');
    await tap(tester, find.text('Show in cakrawala.toml', findRichText: true));
    expect(find.text('cakrawala.toml:3'), findsOne);
    expect(find.text('So it is.'), findsOne);
    await tap(tester, find.text('Rename'));
    // One types over the old name.
    tester.testTextInput.enterText('each_day');
    await tester.pump();
    await enter(tester);
    expect(sent.single, {'do': 'rename', 'step': 'daily', 'name': 'each_day'});
    expect(field('New name'), findsNothing);
  });

  testWidgets('another result can lead into a step, and data has only its place', (tester) async {
    final (view, screen, sent) = await setup(tester, 'daily');
    await tap(tester, list('Add an input'));
    // Everything that comes after it would lead in a circle.
    expect(find.text('Nothing else can lead into it'), findsNothing);
    await tester.sendKeyEvent(LogicalKeyboardKey.escape);
    await wait(tester);
    await tap(tester, press('Remove sales'));
    expect(sent.single, {'do': 'disconnect', 'step': 'daily', 'input': 'sales', 'from': {'step': 'sales', 'result': 'output'}});
    view.again(() => screen.step = 'sales');
    await wait(tester);
    await tester.enterText(field('Where the data is'), 'data/new.csv');
    await enter(tester);
    expect(sent.last, {'do': 'locate', 'step': 'sales', 'data': 'data/new.csv'});
    expect(find.text('Gets'), findsNothing);
  });
}
