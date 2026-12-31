import 'dart:async';

import 'package:cakrawala_app/canvas/cards.dart' show Wire;
import 'package:cakrawala_app/colouring.dart';
import 'package:cakrawala_app/core/door.dart';
import 'package:cakrawala_app/state.dart';
import 'package:flutter_test/flutter_test.dart';

import 'answers.dart';

const Wire _one = (from: 'a', result: 'output', to: 'b', input: 'rows', label: null);
const Wire _answer = (from: 'is_big', result: null, to: 'b', input: null, label: 'yes');

/// What the core says about a wire with a colour.
Json _said(Wire wire, String colour) => {'from': wire.from, 'result': wire.result, 'to': wire.to, 'input': wire.input, 'answer': wire.label, 'colour': colour};
Project _state(int placed, [List<Json>? colours]) => Project({'placed': placed, 'wire_colours': ?colours});

void main() {
  final said = <String>[];
  setUp(said.clear);

  test('a wire has its colour at once, and the core hears of it', () async {
    final server = Answers(onPost: (_, _) => {'placed': 1}), colouring = Colouring(server, say: said.add)..show(_state(0, [_said(_answer, 'pink')]));
    expect(colouring.colours, {_answer: 'pink'});
    var told = 0;
    colouring.addListener(() => told += 1);
    colouring.pick(_one, 'teal');
    expect([colouring.colours, told], [{_answer: 'pink', _one: 'teal'}, 1]);
    final (path, body) = server.posts.single;
    expect([path, body], ['/wires', {'wire': {'from': 'a', 'result': 'output', 'to': 'b', 'input': 'rows', 'answer': null}, 'colour': 'teal'}]);
    await pumpEventQueue();
    // The state that was on its way still speaks of what was before.
    colouring.show(_state(0, [_said(_answer, 'pink')]));
    expect([colouring.colours[_one], told], ['teal', 1]);
    colouring.show(_state(1, [_said(_answer, 'pink'), _said(_one, 'teal')]));
    expect(told, 1);
    // Somebody else took it away.
    colouring.show(_state(1, [_said(_answer, 'pink')]));
    expect([colouring.colours, said], [{_answer: 'pink'}, isEmpty]);
  });

  test('without a colour it looks as usual, and an older core knows none', () async {
    final server = Answers(onPost: (_, _) => {'placed': 1}), colouring = Colouring(server, say: said.add)..show(_state(0, [_said(_one, 'teal')]));
    colouring.pick(_one, null);
    expect([colouring.colours, (server.posts.single.$2 as Json)['colour']], [isEmpty, null]);
    await pumpEventQueue();
    colouring.show(_state(0, [_said(_one, 'teal')]));
    expect(colouring.colours, isEmpty);
    colouring.show(_state(3));
    expect(colouring.colours, isEmpty);
  });

  test('only one message is on its way, and the last colour of each wire counts', () async {
    final waiting = <Completer<Object>>[];
    final server = Answers(onPost: (_, _) => (waiting..add(Completer())).last.future), colouring = Colouring(server, say: said.add)..show(_state(0));
    colouring
      ..pick(_one, 'blue')
      ..pick(_one, 'teal')
      ..pick(_answer, 'orange')
      ..pick(_one, 'purple');
    expect(server.posts, hasLength(1));
    waiting[0].complete({'placed': 1});
    await pumpEventQueue();
    colouring.show(_state(1, [_said(_one, 'blue')]));
    expect(colouring.colours, {_one: 'purple', _answer: 'orange'});
    waiting[1].complete({'placed': 2});
    await pumpEventQueue();
    waiting[2].complete({'placed': 3});
    await pumpEventQueue();
    expect([for (final (_, body) in server.posts) (body as Json)['colour']], ['blue', 'purple', 'orange']);
    expect(colouring.colours, {_one: 'purple', _answer: 'orange'});
  });

  test('what could not be saved goes back, and says why', () async {
    final server = Answers(onPost: (_, body) => (body as Json)['colour'] == 'teal' ? throw const Refusal('trouble', 'The disk is full') : {'placed': 1});
    final colouring = Colouring(server, say: said.add)..show(_state(0, [_said(_one, 'blue')]));
    colouring
      ..pick(_one, 'teal')
      ..pick(_answer, 'pink');
    await pumpEventQueue();
    expect([colouring.colours, said], [{_one: 'blue', _answer: 'pink'}, ['The colour of the wire could not be saved: The disk is full']]);
  });
}
