import 'dart:async';

import 'package:cakrawala_app/canvas/tidy.dart';
import 'package:cakrawala_app/core/door.dart';
import 'package:cakrawala_app/places.dart';
import 'package:flutter_test/flutter_test.dart';

import 'answers.dart';
import 'cafe.dart';

const _none = <String, dynamic>{};

void main() {
  final (:cards, :wires) = cafe();
  final home = tidy(cards, wires);

  test('a card moves at once, and the core hears of it', () async {
    final server = Answers(onPost: (_, _) => {'placed': 1}), placing = Placing(server)..show(cafeState({'placed': 0, 'places': _none}), cards, wires);
    expect(placing.places, home);
    var told = 0;
    placing.addListener(() => told += 1);
    final to = home['shopping']! + const Offset(60, 140);
    placing.put('shopping', to);
    expect([placing.places['shopping'], told], [to, 1]);
    expect({...placing.places, 'shopping': null}, {...home, 'shopping': null}, reason: 'only that card moved');
    final (path, body) = server.posts.single;
    final place = ((body as Json)['cards'] as Json)['shopping'] as Json;
    expect([path, place['after'], (place['by'] as List).every((one) => one is int)], ['/places', 'forecast', true]);
    await pumpEventQueue();
    expect(told, 1, reason: 'the answer changes nothing that shows');
    // The state that was on its way still speaks of what was before, and nothing jumps.
    placing.show(cafeState({'placed': 0, 'places': _none}), cards, wires);
    expect(placing.places['shopping'], to);
    placing.show(cafeState({'placed': 1, 'places': {'shopping': place}}), cards, wires);
    expect(placing.places['shopping'], to);
    // Somebody else moved it back.
    placing.show(cafeState({'placed': 2, 'places': _none}), cards, wires);
    expect(placing.places, home);
    expect(placesOf(cafeState({'places': {'shopping': place}}), cards, wires)['shopping'], to);
  });

  test('tidying can be taken back, and a card that is moved ends that', () async {
    final server = Answers(onPost: (_, _) => {'placed': 1}), placing = Placing(server)..show(cafeState({'placed': 0, 'places': _none}), cards, wires);
    placing.tidy();
    expect(placing.isTidied, false, reason: 'all was in order already');
    final to = home['shopping']! + const Offset(60, 140);
    placing
      ..put('shopping', to)
      ..tidy();
    expect([placing.places, placing.isTidied], [home, true]);
    placing.tidy();
    expect([placing.places['shopping'], placing.isTidied], [to, false]);
    placing
      ..tidy()
      ..put('daily', home['daily']! - const Offset(0, 100));
    expect(placing.isTidied, false);
    await pumpEventQueue();
  });

  test('only one message is on its way, and the last places count', () async {
    final waiting = <Completer<Object>>[];
    final server = Answers(onPost: (_, _) => (waiting..add(Completer())).last.future), placing = Placing(server)..show(cafeState({'placed': 0, 'places': _none}), cards, wires);
    for (final down in [40, 80, 120]) {
      placing.put('shopping', home['shopping']! + Offset(0, down.toDouble()));
    }
    expect(server.posts, hasLength(1));
    waiting[0].complete({'placed': 1});
    await pumpEventQueue();
    expect(server.posts, hasLength(2));
    // The core has the first one only.
    placing.show(cafeState({'placed': 1, 'places': _none}), cards, wires);
    expect(placing.places['shopping'], home['shopping']! + const Offset(0, 120));
    waiting[1].complete({'placed': 2});
    await pumpEventQueue();
    expect(server.posts, hasLength(2));
    expect(placing.places['shopping'], home['shopping']! + const Offset(0, 120));
  });

  test('what could not be saved goes back, and says why', () async {
    var isRefusing = true;
    final server = Answers(onPost: (_, _) => isRefusing ? throw const Refusal('trouble', 'The disk is full') : {'placed': 1});
    final placing = Placing(server)..show(cafeState({'placed': 0, 'places': _none}), cards, wires);
    placing.put('shopping', home['shopping']! + const Offset(0, 100));
    await pumpEventQueue();
    expect([placing.places, placing.trouble], [home, 'The disk is full']);
    isRefusing = false;
    placing.put('shopping', home['shopping']! + const Offset(0, 100));
    await pumpEventQueue();
    expect(placing.trouble, null);
  });

  test('without snapping a card stays where it was dropped, and with it all go to the grid', () async {
    final placing = Placing(Answers(onPost: (_, _) => {'placed': 1}))..show(cafeState({'placed': 0, 'places': _none}), cards, wires);
    expect(placing.isSnapping, true);
    placing.snap(false);
    expect(placing.isSnapping, false);
    final to = home['shopping']! + const Offset(33, 97);
    placing.put('shopping', to);
    expect((placing.places['shopping']! - to).distance, lessThan(0.2));
    placing.snap(true);
    expect([placing.isSnapping, placing.places.values.every((at) => at.dx % 20 == 0 && at.dy % 20 == 0)], [true, true]);
    await pumpEventQueue();
    // A card between the lines says that snapping is off.
    final other = Placing(Answers())..show(cafeState({'places': {'shopping': {'after': 'forecast', 'before': null, 'by': [2.5, 3]}}}), cards, wires);
    expect(other.isSnapping, false);
  });

  test('an open card stays, those below make room, and nothing of that is saved', () {
    final open = [for (final card in cards) card.name == 'chart' ? card.copy(knobs: cards.firstWhere((card) => card.name == 'forecast').knobs, isOpen: true) : card];
    final server = Answers(), placing = Placing(server)..show(cafeState({'places': _none}), open, wires);
    expect([placing.places['chart'], placing.places['shopping']!.dy > home['shopping']!.dy, server.posts], [home['chart'], true, isEmpty]);
  });

  test('nobody hears of an answer after it is gone', () async {
    final answer = Completer<Object>(), placing = Placing(Answers(onPost: (_, _) => answer.future))..show(cafeState(), cards, wires);
    placing
      ..put('shopping', const Offset(900, 900))
      ..dispose();
    answer.complete({'placed': 9});
    await pumpEventQueue();
  });
}
