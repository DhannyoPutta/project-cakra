import 'dart:async';
import 'dart:io';

import 'package:cakrawala_app/change.dart';
import 'package:cakrawala_app/core/door.dart';
import 'package:flutter_test/flutter_test.dart';

import 'made_up.dart';

void main() {
  late List<String> done;
  setUp(() => done = []);

  Changes changesWith(FutureOr<Object?> Function(Asked asked) answer, {String? unsaved}) => Changes(
    madeUp((asked) {
      done.add('${(asked.body! as Json)['change']?['do'] ?? asked.path}');
      return answer(asked);
    }).$1,
    save: (step) async {
      done.add('save $step');
      return unsaved;
    },
    forget: (step) => done.add('forget $step'),
    onGone: (change, id) => done.add('gone ${change.step} $id'),
  );

  test('a change goes to the core as the web page sends it', () async {
    final (server, door) = madeUp((_) => {'undo': null});
    final changes = Changes(server, save: (_) async => null, forget: (_) {}, onGone: (_, _) {});
    expect(await changes.send(Change.addStep(name: 'a', kind: 'sql', from: (step: 'sales', result: 'output')), {'x': 1, 'y': 2}), null);
    expect(door.asked.single.path, '/change');
    expect(door.asked.single.body, {
      'change': {'do': 'add_step', 'name': 'a', 'kind': 'sql', 'from': {'step': 'sales', 'result': 'output'}},
      'place': {'x': 1, 'y': 2},
    });
    expect(changes.standing, 'saved');
    changes.dispose();
  });

  test('what is typed is saved before its step gets another name or goes', () async {
    final changes = changesWith((_) => {'undo': 7});
    expect(await changes.send(Change.delete('daily')), null);
    expect(done, ['save daily', 'delete', 'forget daily', 'gone daily 7']);
    done.clear();
    await changes.send(Change.turn('daily', 'days', '7'));
    expect(done.first, 'turn');
  });

  test('a step stays while something about it cannot be saved', () async {
    final changes = changesWith((_) => {'undo': 7}, unsaved: 'The code of daily is not saved yet.');
    expect(await changes.send(Change.rename('daily', 'day')), 'The code of daily is not saved yet.');
    expect(done, ['save daily']);
    expect(changes.standing, 'refused');
  });

  test('one change waits for the one before, and each says why it was refused', () async {
    final first = Completer<Object?>();
    var times = 0;
    final changes = changesWith((_) => times++ == 0 ? first.future : throw const Refusal('mistake', 'no such step'));
    final ear = Ear(changes);
    final one = changes.send(Change.locate('a', 'a.csv')), two = changes.send(Change.locate('b', 'b.csv'));
    final settled = changes.settled();
    await turns();
    expect(done, ['locate']);
    expect(changes.standing, 'saving');
    first.complete({'undo': null});
    expect(await one, null);
    expect(changes.standing, 'saving');
    expect(await two, 'no such step');
    expect(await settled, 'no such step');
    expect(changes.standing, 'refused');
    expect(await changes.settled(), null);
    expect(ear.times, 4);
  });

  test('a delete that cannot be taken back any more says so', () async {
    Object why = const Refusal('over', 'something else changed');
    final changes = changesWith((_) => throw why);
    expect(await changes.undo(3), (why: 'something else changed', isOver: true));
    // It can work the next time.
    why = const SocketException('gone');
    expect((await changes.undo(3))!.isOver, isFalse);
    expect(await changesWith((_) => {}).undo(3), null);
  });

  test('an answer that comes too late tells nobody', () async {
    final answer = Completer<Object?>();
    final changes = changesWith((_) => answer.future);
    final sent = changes.send(Change.delete('daily'));
    await turns();
    changes.dispose();
    answer.complete({'undo': 1});
    expect(await sent, null);
    expect(done, isNot(contains('gone daily 1')));
  });
}
