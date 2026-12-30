// What the Setup tab offers, and what is typed there.

import 'dart:async';

import 'package:cakrawala_app/core/door.dart';
import 'package:cakrawala_app/panel/setup.dart';
import 'package:cakrawala_app/state.dart';
import 'package:flutter_test/flutter_test.dart';

Json step(String name, List<(String, String)> results, {String? file}) =>
    {'name': name, 'file': file, 'results': [for (final (name, type) in results) {'name': name, 'type': type}]};
Json wire(String from, String to, {String? answer, bool isInput = true}) =>
    {'from': from, 'result': 'output', 'to': to, 'input': isInput ? from : null, 'answer': answer};

final state = Project({
  'steps': [
    step('data', [('output', 'csv')]), step('a', [('one', 'csv'), ('two', 'value')], file: 'nodes/a.sql'),
    step('many', [('output', 'choice')]), step('b', [('output', 'table')], file: 'nodes/b.sql'), step('c', [('output', 'table')]),
  ],
  'wires': [wire('data', 'a'), wire('a', 'b'), wire('b', 'c'), wire('many', 'c', answer: 'yes', isInput: false)],
});

void main() {
  test('only what fits is offered as an input', () {
    List<String> words(String name) => [for (final source in sourcesOf(state, name)) source.words];
    expect(words('b'), ['data', 'a.one', 'a.two', 'many: yes', 'many: no']);
    expect(words('data'), ['many: yes', 'many: no']);
  });

  test('what a step waits for already is not offered again', () {
    expect(waitsOf(state, 'c'), [(from: 'many', answer: 'yes')]);
    expect([for (final source in freeFor(state, 'c')) source.words], ['data', 'a.one', 'a.two', 'many: no', 'b']);
  });

  test('a type that is not in the list stays', () {
    expect([for (final (type, _) in typesFor(isSql: true, now: 'table')) type], ['table', 'choice']);
    expect(typesFor(isSql: false, now: 'gpkg').last.$1, 'gpkg');
    expect(typesFor(isSql: false, now: 'csv').length, typesFor(isSql: false).length);
  });

  test('names and places are made from what is there', () {
    expect(nameFor('data/Sales 2026.csv'), 'sales_2026');
    expect(nameFor('2026-01 (new).parquet'), 'new');
    expect(nameFor('https://example.com/a/rows.csv'), 'rows');
    expect(nameFor(''), '');
    expect(codeFor('a', 'program', '/home/me/x'), 'nodes/a.sh');
    expect(codeFor('a', 'program', r'C:\Users\me'), 'nodes/a.ps1');
    expect(codeFor('', 'python', '/x'), 'nodes/NAME.py');
  });

  test('a new setting is typed as in the file', () {
    expect(settingIn(' days = 7 '), (name: 'days', value: '7'));
    expect(settingIn('where = a = b'), (name: 'where', value: 'a = b'));
    expect(settingIn('days'), (name: 'days', value: ''));
  });

  test('what a step could use is said in words', () {
    May may({bool all = false, bool net = false, bool gpu = false, List<String> paths = const []}) =>
        May({'everything': all, 'network': net, 'gpu': gpu, 'paths': paths});
    expect(mayWords(may()), null);
    expect(mayWords(may(all: true)), 'everything on this computer');
    expect(mayWords(may(net: true, gpu: true, paths: ['/data'])), 'the internet, the graphics card, `/data`');
  });

  test('a step that is read by others leads to the first one with code', () {
    Reader reader(String name, {bool isRead = true}) => (name: name, isRead: isRead);
    expect(toOpen(state, [reader('b', isRead: false), reader('c'), reader('a')]), 'a');
    expect(toOpen(state, [reader('c')]), null);
  });

  test('what was picked shows until the project says something else', () async {
    final draft = Draft('table'), sent = Completer<bool>();
    final done = draft.pick('choice', (_) => sent.future);
    expect(draft.shown, 'choice');
    sent.complete(true);
    await done;
    expect(draft.shown, 'choice');
    draft.value = 'choice';
    draft.value = 'csv';
    expect(draft.shown, 'csv');
    await draft.pick('choice', (_) async => false);
    expect(draft.shown, 'csv');
  });

  test('a text is sent once, when somebody is done with it', () async {
    final sent = <String>[];
    var isTaken = true;
    Future<bool> send(String text) async {
      sent.add(text);
      return isTaken;
    }

    final draft = TextDraft('7');
    draft.type(' 8 ');
    await draft.commit(send);
    // Enter, and then somebody goes somewhere else.
    await draft.commit(send);
    expect([sent, draft.shown], [['8'], ' 8 ']);
    draft.value = '8';
    expect(draft.shown, '8');
    // As it was, or empty, is no change.
    for (final text in ['8 ', ' ']) {
      draft.type(text);
      await draft.commit(send);
      expect([sent.length, draft.shown], [1, '8']);
    }
    // What the project did not take stays, so that one can correct it.
    isTaken = false;
    draft.type('x y');
    await draft.commit(send);
    expect([draft.isWrong, draft.shown], [true, 'x y']);
    draft.drop();
    expect([draft.isWrong, draft.shown], [false, '8']);
    final open = TextDraft('a', canBeEmpty: true)..type('');
    await open.commit(send);
    expect(sent.last, '');
  });
}
