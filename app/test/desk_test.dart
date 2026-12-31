import 'package:cakrawala_app/change.dart';
import 'package:cakrawala_app/core/door.dart';
import 'package:cakrawala_app/desk.dart';
import 'package:cakrawala_app/panel/areas.dart';
import 'package:cakrawala_app/panel/arranging.dart';
import 'package:cakrawala_app/story/on_board.dart';
import 'package:flutter_test/flutter_test.dart';

import 'cafe.dart';
import 'made_up.dart';

void main() {
  TestWidgetsFlutterBinding.ensureInitialized();
  late MadeUp core;
  late Desk desk;
  Object? Function(Asked asked)? answer;

  void begin([Json changed = const {}]) {
    answer = null;
    final (server, door) = madeUp((asked) => answer?.call(asked) ?? const <String, Object>{});
    core = door;
    final arranging = Arranging(door, Arrangement.of(usual(), isHidden: false)), telling = Telling();
    desk = Desk(server, cafeState(changed), hasTerminal: false, arranging: arranging, isTelling: telling);
    addTearDown(() {
      desk.dispose();
      arranging.dispose();
      telling.dispose();
    });
  }

  test('it begins with the first step, and a click goes to another one', () {
    begin();
    expect(desk.step?.name, desk.chosen);
    desk.choose('chart');
    expect(desk.step?.name, 'chart');
    expect(desk.cards.cards.map((card) => card.name), containsAll(['sales', 'chart']));
  });

  test('without a chosen card, the panel is about the last one', () {
    begin();
    desk
      ..choose('chart')
      ..unchoose();
    expect((desk.chosen, desk.step?.name), (null, 'chart'));
    // News is no click.
    desk.state = cafeState({'looks': 99});
    expect(desk.chosen, null);
    desk.choose('chart');
    expect(desk.chosen, 'chart');
    desk
      ..unchoose()
      ..goTo('daily');
    expect(desk.chosen, 'daily');
  });

  test('cards that say the same stay the same', () {
    begin();
    final before = desk.cards.cards;
    desk.state = cafeState({'looks': 99});
    expect(identical(desk.cards.cards, before), isTrue);
  });

  test('a card that moves is told once, and nothing else is worked out again', () async {
    begin();
    answer = (_) => {'placed': 99};
    final stories = desk.stories, at = desk.places['chart']! + const Offset(0, 1000);
    var told = 0;
    desk
      ..addListener(() => told += 1)
      ..placing.put('chart', at);
    await pumpEventQueue();
    expect((desk.places['chart'], told, identical(desk.stories, stories)), (at, 1, true));
  });

  test('a wire that gets a colour is told once, and nothing else is worked out again', () async {
    begin();
    answer = (_) => {'placed': 99};
    final before = desk.cards, wire = before.wires.first;
    var told = 0;
    desk
      ..addListener(() => told += 1)
      ..colouring.pick(wire, 'teal');
    await pumpEventQueue();
    expect((desk.colours[wire], told, identical(desk.cards, before)), ('teal', 1, true));
  });

  test('with a mistake, the cards stay as they were', () {
    begin();
    desk.state = cafeState({'steps': null, 'mistakes': [{'file': 'cakrawala.toml', 'line': 3, 'message': 'no'}]});
    expect((desk.isOld, desk.isBare, desk.cards.cards.isNotEmpty), (true, false, true));
    expect(desk.runThis, isNull);
  });

  test('a project that begins with a mistake has no cards', () {
    begin({'steps': null, 'wires': null, 'overall': null, 'mistakes': [{'file': 'cakrawala.toml', 'line': 3, 'message': 'no'}]});
    expect((desk.isBare, desk.step, desk.order.last), (true, null, 'History'));
  });

  test('a new step is chosen as soon as it is there, with its code', () async {
    begin();
    answer = (asked) => {'undo': null};
    desk.menu = (is_: 'step', from: (step: 'sales', result: 'sales'), to: null, at: const Offset(400, 100));
    expect(await desk.add(Change.addStep(name: 'late', kind: 'sql', from: (step: 'sales', result: null)), 'late', 'Code'), isNull);
    expect((core.asked.lastWhere((one) => one.path == '/change').body! as Json)['place'], isNotNull);
    expect((desk.menu, desk.step?.name == 'late'), (null, false));
    final state = cafeState();
    desk.state = cafeState({'steps': [for (final step in state.steps!) step.json, {...stepOf(state, 'chart').json, 'name': 'late'}]});
    expect((desk.step?.name, desk.order.first), ('late', 'Code'));
  });

  test('a refused change says why and changes nothing', () async {
    begin();
    answer = (_) => throw const Refusal('mistakes', 'this would lead in a circle');
    expect(await desk.send(Change.connect('sales', (step: 'chart', result: null))), 'this would lead in a circle');
  });

  test('a deleted step can come back', () async {
    begin();
    answer = (asked) => asked.path == '/change' ? {'undo': 7} : const <String, Object>{};
    await desk.send(Change.delete('chart'));
    expect(desk.toasts.offer?.words, 'Undo');
    desk.toasts.offer!.act();
    await turns();
    expect(core.paths, contains('/undo'));
    expect(desk.toasts.offer, isNull);
  });

  test('a tab closes if nothing is open, and says what would be lost', () async {
    begin();
    var shows = 0;
    expect(await desk.leave(() => shows += 1), isTrue);
    expect(shows, 0);
  });
}
