// What somebody does with proposals. The core is made up.

import 'dart:async';

import 'package:cakrawala_app/core/door.dart';
import 'package:cakrawala_app/proposals/proposals.dart';
import 'package:cakrawala_app/proposals/proposing.dart';
import 'package:flutter_test/flutter_test.dart';

import '../made_up.dart';

Json one(String name, {String id = '1', List<String> steps = const ['a', 'b']}) => {'name': name, 'id': id, 'at': 1, 'steps': steps, 'is_damaged': false};
Proposals given(List<Json> all) => Proposals({'all': all, 'halves': <Json>[], 'trouble': null});

About aboutOf(String name) => About({
  'name': name, 'proposal': 'p1', 'id': 'i1',
  'steps': [for (final step in ['a', 'b']) {'name': step, 'is': 'changed', 'is_picked': step == 'a'}],
});

const taken = {'files': ['a.sql'], 'new': <String>[], 'before': null, 'earlier': <Json>[], 'is_other': false};

(Proposing, MadeUp, List<String>) proposingWith(Proposals all, FutureOr<Object?> Function(Asked asked) answer, {String? unsaved}) {
  final (server, door) = madeUp(answer);
  final said = <String>[], proposing = Proposing(server, all, say: said.add, save: () async => unsaved);
  addTearDown(proposing.dispose);
  return (proposing, door, said);
}

void main() {
  test('a newer proposal never takes the place of the one that somebody reads', () {
    final (proposing, _, _) = proposingWith(given([]), (_) => null);
    expect([proposing.shown, proposing.isOther], [null, false]);
    proposing.proposals = given([one('b')]);
    proposing.look(proposing.shown!);
    proposing.proposals = given([one('a'), one('b')]);
    expect([proposing.shown!.name, proposing.isOther], ['b', false]);
    // The agent changed it, so it has to be read once more.
    proposing.proposals = given([one('a'), one('b', id: '2')]);
    expect([proposing.shown!.name, proposing.isOther], ['b', true]);
    proposing.look(proposing.shown!);
    expect(proposing.isOther, false);
    proposing.pick('a');
    expect(proposing.shown!.name, 'a');
    proposing.proposals = given([one('b')]);
    expect(proposing.shown!.name, 'b');
  });

  test('only what is ticked is asked for, also after the agent changed the rest', () async {
    final (proposing, door, _) = proposingWith(given([one('x y')]), (_) => {'name': 'x y'});
    await proposing.fetch(Signal());
    final all = proposing.what;
    proposing.tick('x y', 'a');
    expect([proposing.wanted, proposing.what == all], [['b'], false]);
    proposing.proposals = given([one('x y', id: '2', steps: ['a', 'b', 'c'])]);
    await proposing.fetch(Signal());
    expect(door.paths, ['/proposals/x%20y', '/proposals/x%20y?take=b%2Cc']);
    proposing.tick('x y', 'a');
    expect(proposing.wanted, null);
    // It is of this proposal only.
    proposing.tick('x y', 'a');
    proposing.proposals = given([one('other')]);
    expect(proposing.wanted, null);
  });

  test('what is ticked is taken, and then it is a choice of its own again', () async {
    final (proposing, door, said) = proposingWith(given([one('robust')]), (_) => taken);
    proposing.tick('robust', 'b');
    await proposing.take(aboutOf('robust'), proposing.what);
    expect([door.paths.single, door.asked.single.body], ['/proposals/robust/take', {'steps': ['a'], 'id': 'i1'}]);
    expect((proposing.done! as TakenDone).taken.files, ['a.sql']);
    expect([proposing.wanted, said], [null, <String>[]]);
    proposing.forget();
    expect(proposing.done, null);
  });

  test('nothing is taken before what somebody typed is saved, and only once', () async {
    final (unsaved, quiet, why) = proposingWith(given([one('robust')]), (_) => taken, unsaved: 'The code of `a` is not saved.');
    await unsaved.take(aboutOf('robust'), unsaved.what);
    expect([quiet.asked, why, unsaved.done], [<Asked>[], ['The code of `a` is not saved.'], null]);
    final answer = Completer<Json>();
    final (proposing, door, _) = proposingWith(given([one('robust')]), (_) => answer.future);
    final first = proposing.take(aboutOf('robust'), proposing.what);
    expect(proposing.isSending, true);
    await proposing.take(aboutOf('robust'), proposing.what);
    await proposing.refuse(aboutOf('robust'), proposing.what, '');
    answer.complete(taken);
    await first;
    expect([door.asked.length, proposing.isSending], [1, false]);
  });

  test('what was read for other ticks, or before the agent changed it, is neither taken nor refused', () async {
    final (proposing, door, _) = proposingWith(given([one('robust')]), (_) => taken);
    proposing.look(proposing.shown!);
    final read = proposing.what;
    Future<void> answer(String what) async {
      await proposing.take(aboutOf('robust'), what);
      await proposing.refuse(aboutOf('robust'), what, '');
    }

    proposing.tick('robust', 'b');
    await answer(read);
    proposing.tick('robust', 'b');
    proposing.proposals = given([one('robust', id: '2')]);
    await answer(read);
    // Nobody looked at it again.
    await answer(proposing.what);
    expect(door.asked, isEmpty);
  });

  test('a refusal takes its reason along, and says what was left', () async {
    Object? earlier = <Json>[];
    final (proposing, door, said) = proposingWith(given([one('robust')]), (_) => {'earlier': earlier});
    proposing.setWhy('robust', 'too slow');
    expect(proposing.why, 'too slow');
    await proposing.refuse(aboutOf('robust'), proposing.what, proposing.why!);
    expect([door.paths.single, door.asked.single.body], ['/proposals/robust/refuse', {'id': 'p1', 'why': 'too slow'}]);
    expect([proposing.why, proposing.done, said.single], [null, null, '`robust` is refused. Your agent reads your reason when it looks again.']);
    earlier = [{'files': ['a.sql'], 'new': <String>[], 'place': 'old', 'command': null}];
    await proposing.refuse(aboutOf('robust'), proposing.what, ' ');
    expect(proposing.done, isA<RefusedDone>());
    expect([proposing.done!.earlier.single.place, said.last], ['old', '`robust` is refused. Your agent hears that when it looks again.']);
  });

  test('what goes wrong is said, and the choice stays', () async {
    final (proposing, _, said) = proposingWith(given([one('robust')]), (_) => throw const Refusal('stale', 'Your agent changed it.'));
    proposing.tick('robust', 'b');
    await proposing.take(aboutOf('robust'), proposing.what);
    expect([said, proposing.wanted, proposing.done], [['Your agent changed it.'], ['a'], null]);
  });
}
