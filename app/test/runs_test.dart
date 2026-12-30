import 'dart:async';

import 'package:cakrawala_app/core/door.dart';
import 'package:cakrawala_app/runs.dart';
import 'package:cakrawala_app/state.dart';
import 'package:flutter_test/flutter_test.dart';

import 'cafe.dart';
import 'made_up.dart';

Json question(String id) => {'id': id, 'name': 'cafe', 'folder': '/cafe', 'rows': <Json>[], 'rest': <Json>[]};
Json asks(String id, {List<String> steps = const ['big'], bool hasRest = false}) =>
    {'id': id, 'step': null, 'steps': steps, 'text': 'It is heavy.', 'has_rest': hasRest};
Json run({bool isLight = false, bool hasStarted = true}) =>
    {'step': null, 'is_light': isLight, 'seconds': 1, 'is_stopping': false, 'has_started': hasStarted};

/// The café with a question, a run or heavy steps, or nothing of all that.
Project given({Json? first, Json? heavy, Json? now}) => cafeState({'question': first, 'asks': heavy, 'run': now, 'last_run': null, 'is_running_elsewhere': false});

(Runs, MadeUp) runsWith(Project state, FutureOr<Object?> Function(Asked asked) answer, {Future<List<String>> Function()? save}) {
  final (server, door) = madeUp(answer);
  final runs = Runs(server, state, save: save ?? () async => []);
  addTearDown(runs.dispose);
  return (runs, door);
}

void main() {
  test('nothing runs before the yes, and then what was wanted runs', () async {
    final (runs, door) = runsWith(given(first: question('q1')), (_) => {'started': true});
    expect(runs.open, null);
    await runs.start('daily');
    expect(door.asked, isEmpty);
    expect((runs.open! as FirstOpen).question.id, 'q1');
    expect((runs.open! as FirstOpen).changed, null);
    await runs.allow('q1');
    expect(door.paths, ['/allow', '/run']);
    expect(door.asked[0].body, {'id': 'q1'});
    expect(door.asked[1].body, {'step': 'daily'});
    expect(runs.open, null);
  });

  test('a yes counts only for the question that was on the screen', () async {
    final (runs, door) = runsWith(given(first: question('q1')), (_) => throw const Refusal('question_changed', 'another one'));
    await runs.start();
    await runs.allow('q1');
    // The new one is on its way.
    expect((runs.open! as FirstOpen).question.id, 'q1');
    runs.state = given(first: question('q2'));
    expect((runs.open! as FirstOpen).question.id, 'q2');
    expect((runs.open! as FirstOpen).changed, 'answered');
    expect(changedWords('answered'), contains('nothing ran'));
    expect(door.paths, ['/allow']);
    // This one changed before anybody answered.
    runs.state = given(first: question('q3'));
    expect((runs.open! as FirstOpen).changed, 'open');
  });

  test('an answer to a question that is gone does nothing', () async {
    final (runs, door) = runsWith(given(first: question('q1')), (_) => {'started': true});
    await runs.start();
    runs.state = given(first: question('q2'));
    await runs.allow('q1');
    expect([door.asked, runs.open!.key], [isEmpty, 'q2']);
    runs.state = given(heavy: asks('h1', hasRest: true));
    runs.state = given(heavy: asks('h2', hasRest: true));
    await runs.answer('h1', withThem: true);
    await runs.answer('q2', withThem: true);
    await runs.allow('h2');
    expect([door.asked, runs.open!.key], [isEmpty, 'h2']);
  });

  test('a click is not lost when the project just began to need a yes', () async {
    var isKnown = false;
    final (runs, door) = runsWith(given(), (asked) => asked.path != '/run' || isKnown ? {'started': true} : throw const Refusal('asks_first', 'asks'));
    await runs.start('daily');
    // The question comes with the state.
    expect(runs.open, null);
    runs.state = given(first: question('q1'));
    expect((runs.open! as FirstOpen).question.id, 'q1');
    // The first one that is shown is no other one.
    expect((runs.open! as FirstOpen).changed, null);
    isKnown = true;
    await runs.allow('q1');
    expect(door.asked.last.body, {'step': 'daily'});
  });

  test('a yes in a terminal closes the question', () async {
    final (runs, _) = runsWith(given(first: question('q1')), (_) => null);
    await runs.start();
    runs.state = given();
    expect(runs.open, null);
    // Another question later is not shown before somebody wants to run something.
    runs.state = given(first: question('q2'));
    expect(runs.open, null);
  });

  test('heavy steps are asked about, and an answer says for which question it is', () async {
    final (runs, door) = runsWith(given(heavy: asks('h1', hasRest: true)), (_) => {'started': true});
    expect((runs.open! as HeavyOpen).asks.id, 'h1');
    await runs.answer('h1', withThem: false);
    expect(door.asked.single.body, {'step': null, 'heavy': {'id': 'h1', 'allow': false}});
    // While something runs, nothing is asked.
    runs.state = given(heavy: asks('h1'), now: run());
    expect(runs.open, null);
  });

  test('a question that is closed stays closed, until a run needs it again', () async {
    final (runs, door) = runsWith(given(heavy: asks('h1')), (_) => {'started': false});
    runs.close();
    expect(door.asked.single.body, {'id': 'h1'});
    expect(runs.open, null);
    expect(runs.words, 'Nothing ran.');
    await runs.start();
    expect(runs.open, isA<HeavyOpen>());
  });

  test('a run has what was typed last, or it does not start', () async {
    var unsaved = ['daily', 'chart'];
    final (runs, door) = runsWith(given(), (_) => {'started': true}, save: () async => unsaved);
    await runs.start();
    expect((runs.open! as TroubleOpen).text, 'The code of daily is not saved yet, so nothing ran. Its Code tab says why.');
    expect(door.asked, isEmpty);
    runs.close();
    expect((runs.open, runs.said), (null, null));
    unsaved = [];
    await runs.start();
    expect(door.paths, ['/run']);
  });

  test('two clicks start one run', () async {
    final answer = Completer<Object?>();
    final (runs, door) = runsWith(given(), (_) => answer.future);
    unawaited(runs.start());
    unawaited(runs.start());
    await turns();
    expect((door.asked.length, runs.isSending), (1, true));
    // It may be starting right now.
    runs.close();
    expect(runs.said, null);
    answer.complete({'started': true});
    await turns();
    expect(runs.isSending, isFalse);
  });

  test('what went wrong is said, but not mistakes, which are listed already', () async {
    var no = const Refusal('mistakes', 'the project has a mistake');
    final (runs, _) = runsWith(given(), (_) => throw no);
    await runs.start();
    expect(runs.open, null);
    no = const Refusal('trouble', 'the disk is full');
    await runs.start();
    expect((runs.open! as TroubleOpen).text, 'the disk is full');
    no = const Refusal('no_run', 'nothing runs');
    runs.close();
    await runs.stop();
    expect(runs.open, null);
    no = const Refusal('trouble', 'x');
    await runs.stop();
    expect((runs.open! as TroubleOpen).text, startsWith('Could not stop the run.'));
    runs.close();
    await runs.turnLight(true);
    expect((runs.open! as TroubleOpen).text, 'x');
  });

  testWidgets('light SQL is told about only when it takes long', (tester) async {
    final (runs, _) = runsWith(given(now: run(isLight: true)), (_) => null);
    final ear = Ear(runs);
    expect((runs.seen, runs.words), (null, ''));
    await tester.pump(const Duration(seconds: 2));
    expect((runs.words, ear.times), ('Running light SQL.', 1));
    runs.state = given();
    runs.state = given(now: run(hasStarted: false));
    expect(runs.words, 'Checking the data first.');
    runs.state = Project({...given().json, 'is_running_elsewhere': true});
    expect(runs.words, contains('in a terminal'));
    runs.state = Project({...given().json, 'last_run': {'words': '3 steps in 2 s', 'is_good': true, 'was_stopped': false, 'notice': null}});
    expect(runs.words, '3 steps in 2 s');
  });

  test('the careful answer about heavy steps is the one that stands out', () {
    List<String> words(Json heavy) => [for (final one in answersTo(HeavyOpen(Asks(heavy)))) one.isMain ? '[${one.words}]' : one.words];
    expect(words(asks('h', hasRest: true)), ['[Run only the rest]', 'Run big too', 'Run nothing']);
    expect(words(asks('h', steps: ['a', 'b'])), ['[Run nothing]', 'Run them']);
    expect([for (final one in answersTo(FirstOpen(FirstQuestion(question('q')), null))) one.does], ['allow', 'close']);
    expect(answersTo(const TroubleOpen('x')).single.words, 'Close');
  });

  test('a question explains only the words that it has', () {
    Json row(bool isCommand, List<String> kinds) =>
        {'step': 'a', 'is_command': isCommand, 'words': [for (final kind in kinds) {'text': 'x', 'is': kind}], 'below': <String>[], 'notes': <Object>[]};
    List<String> kinds(List<Json> rows) => [for (final one in meaningsIn(FirstQuestion({...question('q'), 'rows': rows}))) one.kind];
    expect(kinds([row(true, ['plain', 'command'])]), ['command', 'plain']);
    // Those are our words, and no command.
    expect(kinds([row(false, ['plain', 'option'])]), isEmpty);
  });
}
