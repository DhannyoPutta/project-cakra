import 'dart:async';

import 'package:cakrawala_app/core/door.dart';
import 'package:cakrawala_app/history/looking.dart';
import 'package:flutter_test/flutter_test.dart';

import '../cafe.dart';
import '../made_up.dart';
import 'history_test.dart' show idsOf, listJson, past, room;

Json then(int id) => {...cafeState().json, 'past': past(id)};
Json back(int id) => {
  'id': 'q$id', 'run': past(id), 'changed': ['a.sql'], 'new': <String>[], 'cards': 0,
  'stays': <String>[], 'missing': <String>[], 'fits': null, 'is_empty': false,
};

void main() {
  late List<String> said;
  setUp(() => said = []);

  (History, MadeUp) historyWith(FutureOr<Object?> Function(Asked asked) answer, {String? unsaved}) {
    final (server, door) = madeUp(answer);
    final history = History(server, say: said.add, save: () async => unsaved);
    addTearDown(history.dispose);
    return (history, door);
  }

  test('the list is asked for again until all of its values are read', () async {
    var times = 0;
    final (history, door) = historyWith((_) => {...listJson([3, 2], hasMore: true), 'is_whole': ++times == 3});
    final ear = Ear(history);
    await history.refresh(Signal());
    expect((door.asked.length, ear.times), (3, 3));
    await history.more();
    expect(door.paths.last, '/history?before=2');
    // Something that never ends is not asked for ever.
    times = 10;
    await history.refresh(Signal());
    expect(door.asked.length, 24);
  });

  test('a list that does not come says why, and nobody hears of one that is not needed', () async {
    final (history, _) = historyWith((_) => throw const Refusal('trouble', 'the ledger is damaged'));
    await history.refresh(Signal()..abort());
    expect(history.problem, null);
    await history.refresh(Signal());
    expect(history.problem, 'the ledger is damaged');
  });

  test('only the last click on a run counts', () async {
    final slow = Completer<Object?>();
    final (history, _) = historyWith((asked) => asked.path == '/history/1' ? slow.future : then(2));
    final now = history.server;
    history.compare((one: 9, other: null));
    final first = history.look(1);
    await history.look(2);
    slow.complete(then(1));
    await first;
    expect((history.then!.past.id, history.pair), (2, (one: 2, other: null)));
    // It is the same one each time, or a table would be read again.
    expect((history.server.past, identical(history.server, history.server)), (2, true));
    history.leave();
    expect((history.then, history.pair, identical(history.server, now)), (null, null, true));
    expect(said, isEmpty);
  });

  test('the question about a run does not come after somebody left it', () async {
    final slow = Completer<Object?>();
    final (history, _) = historyWith((asked) => asked.path.endsWith('/back') ? slow.future : then(1));
    await history.look(1);
    final asked = history.ask();
    history.leave();
    slow.complete(back(1));
    await asked;
    expect(history.asked, null);
    await history.look(1);
    expect(history.asked, null);
  });

  test('a run comes back only after what was typed is saved, and says so', () async {
    final (stuck, _) = historyWith((_) => then(1), unsaved: 'The code of a is not saved yet. Its Code tab says why.');
    await stuck.look(1);
    await stuck.ask();
    expect(said.single, 'The code of a is not saved yet. Its Code tab says why, after a click on Back to now.');
    said.clear();

    final (history, door) = historyWith((asked) => asked.body != null ? {} : asked.path.endsWith('/back') ? back(1) : then(1));
    await history.look(1);
    await history.ask();
    expect(history.asked!.id, 'q1');
    await history.bringBack('q1');
    expect(door.asked.last.path, '/history/1/back');
    expect(door.asked.last.body, {'id': 'q1'});
    expect((history.then, history.asked), (null, null));
    expect(said.single, startsWith('The project is as it was at 15:41 '));
  });

  test('a yes to a question that is gone brings nothing back', () async {
    final (history, door) = historyWith((asked) => asked.path.endsWith('/back') ? back(1) : then(1));
    await history.look(1);
    await history.ask();
    await history.bringBack('q0');
    expect([door.asked.where((one) => one.body != null), history.asked!.id], [isEmpty, 'q1']);
  });

  test('if something changed in the meantime, the question closes and says why', () async {
    final (history, _) = historyWith((asked) {
      if (asked.body != null) throw const Refusal('changed', 'a.sql changed');
      return asked.path.endsWith('/back') ? back(1) : then(1);
    });
    await history.look(1);
    await history.ask();
    await history.bringBack('q1');
    expect((history.asked, history.then!.past.id, said.single), (null, 1, 'a.sql changed'));
  });

  test('a star and the limit are kept', () async {
    final (history, door) = historyWith((asked) => switch (asked.path) {
      '/history' => listJson([2, 1]),
      '/history/1/star' => {'has_star': true},
      _ => asked.body.toString().contains('GB') ? {...room, 'limit': '20 GB'} : throw const Refusal('bad_limit', 'no such size'),
    });
    await history.refresh(Signal());
    await history.star(1, true);
    expect(door.asked.last.body, {'on': true});
    expect([for (final run in history.list!.runs) run.hasStar], [false, true]);
    expect(await history.limit('20 GB'), null);
    expect(history.list!.room.limit, '20 GB');
    expect(await history.limit('much'), 'no such size');
    expect(idsOf(history.list!), [2, 1]);
  });
}
