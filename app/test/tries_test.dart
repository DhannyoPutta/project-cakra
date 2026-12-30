import 'dart:async';

import 'package:cakrawala_app/core/door.dart';
import 'package:cakrawala_app/scratch/tries.dart';
import 'package:cakrawala_app/scratch/trying.dart';
import 'package:cakrawala_app/views/views.dart' show WrongLine;
import 'package:flutter_test/flutter_test.dart';

import 'core_with_answers.dart';

const ran = {'id': 1, 'is_current': true, 'seconds': 0.1, 'has_rows': true, 'rows': 7, 'pictures': 0, 'text': null, 'printed': '', 'mistake': null};
const light = {
  'id': 1, 'language': 'sql', 'text': 'FROM daily', 'edit': 1, 'is_known': true, 'reads': ['daily'],
  'weight': {'words': 'light', 'grade': 'light', 'bytes': 3100, 'work': '3.1 kB', 'mostly': null, 'by': 'plan'},
  'unknown': null, 'mistake': null, 'needs': null, 'question': null, 'asks': null, 'is_light': true, 'is_running': false, 'seconds': null, 'ran': ran,
};
Try one([Json fields = const {}]) => Try({...light, ...fields});

void main() {
  testWidgets('what is typed is sent once, a moment after the last key, and never twice at the same time', (tester) async {
    final sent = <(String, String)>[];
    var letGo = Completer<void>();
    final typed = Typed(one(), (language, text) async {
      sent.add((language, text));
      await (letGo = Completer()).future;
      return sent.length + 1;
    });
    typed.type('FROM d');
    await tester.pump(const Duration(milliseconds: 399));
    typed.type('FROM da');
    await tester.pump(const Duration(milliseconds: 399));
    expect(sent, isEmpty);
    await tester.pump(const Duration(milliseconds: 1));
    expect(sent, [('sql', 'FROM da')]);
    // One more key while that is on its way.
    typed.type('FROM day');
    final done = typed.flush();
    expect(sent.length, 1);
    letGo.complete();
    await tester.pump();
    expect(sent[1].$2, 'FROM day');
    expect(typed.isUnsaved, isTrue);
    letGo.complete();
    expect(await done, isTrue);
    expect(typed.isUnsaved, isFalse);
    // An answer to what was there before says nothing about this.
    expect(typed.isMeant(one({'edit': 2})), isFalse);
    expect(typed.isMeant(one({'edit': 3})), isTrue);
    typed.type('and nobody waits for it');
    typed.dispose();
  });

  test('what could not be sent stays, and goes with the next one', () async {
    var isGone = true;
    final typed = Typed(one(), (_, _) async => isGone ? throw const Refusal('trouble', 'gone') : 2);
    typed.type('FROM x');
    expect(await typed.flush(), isFalse);
    expect((typed.text, typed.trouble, typed.isUnsaved), ('FROM x', 'gone', true));
    isGone = false;
    expect(await typed.flush(), isTrue);
    expect(typed.trouble, null);
  });

  test('what another window typed comes here too, but never over something newer', () {
    final typed = Typed(one(), (_, _) async => 9);
    expect(typed.meet(one({'text': 'FROM other', 'edit': 2})), isTrue);
    expect(typed.text, 'FROM other');
    expect(typed.meet(one({'text': 'FROM old', 'edit': 1})), isFalse);
    typed.type('FROM mine');
    expect(typed.meet(one({'text': 'FROM other', 'edit': 3})), isFalse);
    expect(typed.text, 'FROM mine');
    typed.dispose();
  });

  test('light SQL needs no click, and everything else does', () {
    bool needs(Json fields, {bool isOn = true}) => needsClick(one(fields), isOn: isOn);
    expect(needs({}), isFalse);
    expect(needs({}, isOn: false), isTrue);
    expect(needs({'language': 'python'}), isTrue);
    expect(needs({'is_light': false}), isTrue);
    expect(needs({'text': ' \n'}, isOn: false), isFalse);
    // It cannot run, so nobody has to click.
    const wrong = {'mistake': {'line': 1, 'message': 'no'}, 'is_light': false};
    expect(needs({...wrong, 'weight': null}, isOn: false), isFalse);
    expect(needs({'needs': 'daily'}, isOn: false), isFalse);
    // It ran and took too much, and can have more room now.
    expect(needs(wrong), isTrue);
    // It answers in a moment, or somebody stopped it.
    expect(needs({'ran': null, 'seconds': 0.1}), isFalse);
    expect(needs({'ran': null}), isTrue);
    // Nobody knows yet, so there is no button that goes away again.
    expect(needs({'is_known': false, 'is_light': false}), isFalse);
  });

  test('below a try stands what it reads and what became of it', () {
    String foot([Json fields = const {}]) => footOfTry(one(fields), isMeant: true);
    expect(foot(), 'Reads `daily`. 7 rows, not saved.');
    expect(foot({'reads': ['daily', 'forecast.cups'], 'ran': null}), 'Reads `daily` and `forecast.cups`. Has not run yet.');
    expect(foot({'reads': <String>[], 'ran': {...ran, 'rows': null}}), 'Not saved.');
    expect(foot({'ran': {...ran, 'is_current': false}}), 'Reads `daily`. This result is from before your last change.');
    expect(foot({'needs': 'daily'}), 'Run `daily` first. It has no result yet.');
    expect(foot({'text': ''}), 'Write SQL, and use any step by its name.');
  });

  test('its weight has the words of the cards', () {
    expect(weightOf(one()), (word: 'Light', tone: 'light', rest: ', 3.1 kB of work'));
    expect(weightOf(one({'language': 'python', 'weight': null})), (word: 'weight unknown', tone: 'note', rest: ''));
    expect(weightOf(one({'text': ''})), null);
  });

  test('a mistake says its line once', () {
    String words(int? line, String message) => wrongWords(WrongLine({'line': line, 'message': message}));
    expect(words(2, 'no `x`'), 'Line 2: no `x`');
    expect(words(2, 'Line 2: best\nNameError'), 'Line 2: best\nNameError');
    expect(words(null, 'no'), 'no');
  });

  group('working on tries', () {
    late MadeUp core;
    late Trying trying;
    late List<String> said;
    Json question(String id) => {'id': id, 'name': 'cafe', 'folder': '/', 'rows': <Object>[], 'rest': <Object>[]};
    Json asks(String id) => {'id': id, 'step': null, 'steps': <Object>[], 'text': 'heavy', 'has_rest': false};
    List<String> paths() => [for (final (path, _) in core.asked) path.substring('/api/at/4/tries'.length)];
    setUp(() {
      core = MadeUp((path, body) => path.endsWith('/tries') ? {'id': 2} : {'edit': 5});
      said = [];
      trying = Trying(core.server, [one()], say: said.add);
    });

    test('a run sends the last keys first', () async {
      trying.of(one()).type('FROM sales');
      expect(trying.isUnsaved, isTrue);
      await trying.run(1);
      expect(paths(), ['/1', '/1/run']);
      expect(core.asked.first.$2, {'language': 'sql', 'text': 'FROM sales'});
      expect(core.asked.last.$2, {'allow': null});
      expect(trying.isUnsaved, isFalse);
    });

    test('nothing runs if the last keys are not saved', () async {
      core.answer = (_, _) => throw const Refusal('trouble', 'The disk is full');
      trying.of(one()).type('FROM sales');
      await trying.run(1);
      expect(paths(), ['/1']);
      expect(said, ['The disk is full']);
      expect(await trying.flush(), 'Try 1 is not saved yet. The Scratchpad tab says why.');
      expect(await trying.makeStep(1, 'sold'), 'The disk is full');
      trying.dispose();
    });

    test('a yes counts for the question that was read, and the try runs after it', () async {
      await trying.run(1);
      expect(trying.open, null);
      trying.tries = [one({'question': question('a')})];
      expect((trying.open!.question!.id, trying.open!.hasChanged), ('a', false));
      // The project changed just before the yes.
      core.answer = (path, _) => path.endsWith('/allow') ? throw const Refusal('question_changed', 'no') : const <String, Object>{};
      await trying.allow('a');
      expect(trying.open, null, reason: 'the new one comes with the state');
      trying.tries = [one({'question': question('b')})];
      expect((trying.open!.question!.id, trying.open!.hasChanged), ('b', true));
      core.answer = (_, _) => const <String, Object>{};
      await trying.allow('b');
      expect(paths(), ['/1/run', '/1/allow', '/1/allow', '/1/run']);
      expect(core.asked[2].$2, {'id': 'b'});
      expect(trying.open, null);
      expect(said, isEmpty);
    });

    test('an answer to a question that is gone does nothing', () async {
      await trying.run(1);
      trying.tries = [one({'question': question('a')})];
      trying.tries = [one({'question': question('b')})];
      await trying.allow('a');
      trying.tries = [one({'asks': asks('h')})];
      trying.tries = [one({'asks': asks('i')})];
      await trying.answer('h', withIt: true);
      await trying.answer('h', withIt: false);
      expect([paths(), trying.open!.asks!.id], [['/1/run'], 'i']);
    });

    test('heavy work needs its own yes', () async {
      await trying.run(1);
      trying.tries = [one({'asks': asks('h')})];
      expect(trying.open!.asks!.id, 'h');
      await trying.answer('h', withIt: true);
      expect(core.asked.last.$2, {'allow': 'h'});
      expect(trying.open, null);
      trying.tries = [one({'asks': asks('i')})];
      expect(trying.open, isNotNull);
      await trying.answer('i', withIt: false);
      expect(trying.open, null);
      expect(core.asked.length, 2);
    });

    test('a question is gone with another text, while it runs, and if nobody clicked', () async {
      trying.tries = [one({'question': question('a')})];
      expect(trying.open, null);
      await trying.run(1);
      expect(trying.open, isNotNull);
      trying.tries = [one({'question': question('a'), 'is_running': true})];
      expect(trying.open, null);
      trying.tries = [one({'question': question('a')})];
      trying.forgetWish(1);
      expect(trying.open, null);
    });

    test('one is added, stopped and deleted, and what is gone has nothing to save', () async {
      await trying.add('python');
      expect(trying.newest, 2);
      trying.met();
      expect(trying.newest, null);
      await trying.stop(1);
      final typed = trying.of(one());
      typed.type('x');
      trying.tries = [];
      expect(typed.isGone, isTrue);
      expect(trying.isUnsaved, isFalse);
      await trying.remove(2);
      expect(paths(), ['', '/1/stop', '/2/delete']);
      expect(await trying.makeStep(3, 'most'), null);
      trying.dispose();
      await trying.stop(1);
    });
  });
}
