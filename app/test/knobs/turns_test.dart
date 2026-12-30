import 'dart:async';

import 'package:cakrawala_app/knobs/turns.dart';
import 'package:cakrawala_app/state.dart';
import 'package:flutter_test/flutter_test.dart';

import '../cafe.dart';

void main() {
  late List<String> sent, said;
  late List<Completer<String?>> answers;
  late Turns turns;

  /// The steps as the core says them, with this many `days` for the forecast.
  List<Step> steps([String days = '7']) {
    final state = cafeState(), forecast = stepOf(state, 'forecast');
    ((forecast.json['setup'] as Map)['knobs'] as List).first..['value'] = days..['usual'] = '7'..['is_set'] = days != '7';
    return state.steps!;
  }

  String? daysIn(List<Step> steps) => steps.firstWhere((step) => step.name == 'forecast').setup.knobs.first.value;
  Future<void> answer(String? why) async {
    answers.removeAt(0).complete(why);
    await pumpEventQueue();
  }

  setUp(() {
    sent = [];
    said = [];
    answers = [];
    turns = Turns(
      send: (step, name, value) {
        sent.add('$step.$name = $value');
        return (answers..add(Completer())).last.future;
      },
      say: said.add,
    )..show(steps(), 1);
  });

  test('a value shows at once, and only the last of many is sent after the first', () async {
    final before = steps();
    expect(turns.apply(before), same(before));
    for (final days in ['8', '9', '10']) {
      turns.turn('forecast', 'days', days);
      expect(daysIn(turns.apply(steps())), days);
    }
    expect(sent, ['forecast.days = 8']);
    await answer(null);
    expect(sent, ['forecast.days = 8', 'forecast.days = 10']);
    await answer(null);
    expect([sent.length, await turns.settled()], [2, null]);
    // The project says it, and then somebody writes something else into the file.
    turns.show(steps('10'), 2);
    expect(daysIn(turns.apply(steps('11'))), '11');
  });

  test('an older look does not take the value away, but the second one after it does', () async {
    turns.turn('forecast', 'days', '8');
    await answer(null);
    turns.show(steps(), 2);
    expect(daysIn(turns.apply(steps())), '8');
    turns.show(steps(), 3);
    expect(daysIn(turns.apply(steps())), '7');
  });

  test('a refused value goes back to the last one that was saved, and says why', () async {
    turns.turn('forecast', 'days', '9');
    await answer(null);
    turns.turn('forecast', 'days', 'soon');
    expect(daysIn(turns.apply(steps())), 'soon');
    await answer('`days` is a whole number');
    expect([daysIn(turns.apply(steps())), said, await turns.settled()], ['9', ['`days` is a whole number'], '`days` is a whole number']);
  });

  test('a refusal says nothing if there is a newer value already', () async {
    turns
      ..turn('forecast', 'days', 'soon')
      ..turn('forecast', 'days', '9');
    await answer('no');
    expect([daysIn(turns.apply(steps())), said, sent.last], ['9', isEmpty, 'forecast.days = 9']);
    await answer(null);
  });

  test('settled waits for all of them', () async {
    turns
      ..turn('forecast', 'days', '8')
      ..turn('chart', 'title', 'x');
    var isSettled = false;
    final settled = turns.settled().then((_) => isSettled = true);
    await answer(null);
    expect(isSettled, false);
    await answer(null);
    await settled;
  });

  test('nobody hears of an answer after it is gone', () async {
    turns
      ..turn('forecast', 'days', '8')
      ..dispose();
    await answer('no');
    expect(said, isEmpty);
  });
}
