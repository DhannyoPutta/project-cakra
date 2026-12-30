// What the app says about the proposals of agents.

import 'package:cakrawala_app/core/door.dart';
import 'package:cakrawala_app/names.dart';
import 'package:cakrawala_app/proposals/proposals.dart';
import 'package:cakrawala_app/views/views.dart' show Shown, View, differing, nothingShown;
import 'package:flutter_test/flutter_test.dart';

Waiting waiting(String name, List<String> steps, {bool isDamaged = false}) =>
    Waiting({'name': name, 'id': name, 'at': 1, 'steps': steps, 'is_damaged': isDamaged});
ProposedStep step(String name, [Json more = const {}]) => ProposedStep({
  'name': name, 'is': 'changed', 'is_picked': true, 'is_free': true, 'needed_by': <String>[], 'used_by': <String>[], 'files': ['$name.sql'],
  'work': [null, null], 'columns_gone': null, 'columns_new': null, 'view': null, ...more,
});
ProposedFile file(String name) => ProposedFile({'file': name, 'is_project': name == 'cakrawala.toml', 'is_new': false, 'lines': <Json>[], 'notes': <String>[]});
ProposedWeight weight(String? work, {bool isAtLeast = false, String? grade = 'light', String? growth}) =>
    ProposedWeight({'grade': grade, 'growth': growth, 'at_least': isAtLeast, 'work': work, 'mostly': null});
Shown card(String? title, String value) => Shown({...nothingShown.json, 'title': title, 'value': value, 'line': 1, 'mistake': null});
View view(List<Shown> cards, {String? title}) => View({'name': 'week', 'title': title, 'version': '', 'mistake': null, 'cards': cards});
ProposedResult result(String is_, [String words = '', Json more = const {}]) =>
    ProposedResult({'step': 'a', 'result': null, 'shows': 'rows', 'is': is_, 'words': words, 'notes': <String>[], 'tone': 'note', ...more});
About about(Json more) => About({'name': 'robust', 'proposal': 'p', 'at': 1, 'why': '', 'id': 'i', 'trouble': null, 'steps': <Json>[], ...more});

void main() {
  test('nobody says of a chart that it changes nothing else, because its step keeps a result for it', () {
    expect(quietWords(['daily']), null);
    expect(
      quietWords(['daily', 'views/week.toml']),
      'A view and a story run nothing, so they add no weight and no rights. Without the tick, they stay as they are.',
    );
    final chart = quietWords(['charts/cups.toml'])!;
    expect(chart, startsWith('A chart runs nothing by itself, but its step then keeps its result on this computer, also if it comes from a database.'));
    expect(chart, isNot(matches('no weight|view')));
    expect(quietWords(['stories/daily.md', 'charts/cups.toml']), matches(r'^A view and a story .+ A chart runs nothing by itself.+ Without the tick'));
  });

  test('the line at the top names every proposal that can be read', () {
    expect(topWords([]), null);
    expect(topWords([waiting('old', [], isDamaged: true)]), null);
    expect(topWords([waiting('robust', ['a'])]), (words: 'Your agent proposes a change: robust.', button: 'Look at it'));
    expect(topWords([waiting('a', []), waiting('b', []), waiting('c', [])])?.words, 'Your agent proposes 3 changes: a, b and c.');
  });

  test('a card says which proposal would change it', () {
    final marks = marksOf([waiting('robust', ['a', 'b']), waiting('faster', ['b'])]);
    expect(marks, {'a': 'changed by robust', 'b': 'changed by 2 proposals'});
  });

  test('how long ago is as one would say it', () {
    final now = DateTime(2026, 12, 27, 22);
    String ago(int minutes) => agoOf(now.millisecondsSinceEpoch / 1000 - minutes * 60, now);
    expect([for (final minutes in [0, 1, 5, 60, 150]) ago(minutes)], ['just now', '1 minute ago', '5 minutes ago', '1 hour ago', '2 hours ago']);
    expect(ago(24 * 60), 'at 22:00 yesterday');
    // A clock that was set back.
    expect(ago(-3), 'just now');
  });

  test('the work is one number if it stays the same', () {
    expect(workWords(weight('2 MB'), weight('2 MB')), '2 MB of work in both');
    expect(workWords(weight('2 MB'), weight('2 MB', isAtLeast: true)), '2 MB of work before, at least 2 MB after');
    expect(workWords(weight(null), weight('2 MB')), '2 MB of work after');
    expect(workWords(weight(null), weight(null)), null);
  });

  test('how heavy it is, and how the work grows only if that differs', () {
    expect(gradeWords(weight(null)), (words: 'light', tone: 'light'));
    expect(gradeWords(weight(null, isAtLeast: true)).words, 'at least light');
    expect(gradeWords(weight(null, grade: null)), (words: 'not known yet', tone: 'note'));
    expect(growthWords(weight(null, growth: 'O(n)'), weight(null, growth: 'O(n)')), null);
    expect(growthWords(weight(null, growth: 'O(n)'), weight(null)), (before: 'O(n)', now: 'growth unknown'));
  });

  test('a step says what happens to it and who uses it', () {
    expect(stepWords(step('a', {'used_by': ['b', 'c']})), 'code changed. `b` and `c` use it');
    expect(stepWords(step('a', {'files': <String>[], 'used_by': ['b']})), 'setup changed. `b` uses it');
    expect(stepWords(step('a', {'is': 'new'})), 'a new step');
    expect(changesOf(step('a', {'work': ['2 MB', '3 GB'], 'columns_gone': ['x'], 'columns_new': ['y', 'z']})), [
      '2 MB of work before, 3 GB after.', 'Without the column `x`.', 'With the new columns `y` and `z`.',
    ]);
    expect(changesOf(step('a', {'work': ['2 MB', '2 MB'], 'columns_gone': <String>[], 'columns_new': <String>[]})), <String>[]);
    expect(alongWords(step('a', {'needed_by': ['b']})), 'It comes along, because `b` needs it.');
    expect(alongWords(step('a')), null);
    expect([step('a').canTurn, step('a', {'needed_by': ['b']}).canTurn, step('a', {'is_free': false}).canTurn], [true, false, false]);
  });

  test('views and stories have words of their own', () {
    String words(View? before, View now) => stepWords(step('views/week.toml', {'view': {'before': before, 'now': now}}));
    final x = card('x', 'a'), y = card('y', 'a'), z = card('z', 'a');
    expect(words(null, view([x])), 'a new view with 1 card');
    expect(words(view([x]), view([x, y])), 'view, 1 new card');
    expect(words(view([x, y, z]), view([card('x', 'b')])), 'view, 1 card changed, 2 cards gone');
    expect(words(view([x]), view([x])), 'view changed');
    expect(stepWords(step('stories/total.md')), 'story changed');
    expect(stepWords(step('stories/total.md', {'is': 'new'})), 'a new story');
    expect(pieceOf('stories/con-.md'), (kind: 'story', title: 'con'));
    expect(pieceOf('views/week-.toml'), (kind: 'view', title: 'week-'));
    expect(counted(['a']), '1 step');
    expect(counted(['a', 'b', 'views/week.toml']), '2 steps and 1 view');
    expect(counted(['views/week.toml', 'stories/a.md', 'stories/b.md']), '1 view and 2 stories');
    expect(
      alongWords(step('a', {'needed_by': ['b', 'views/week.toml', 'stories/a.md']})),
      'It comes along, because `b`, the view `week` and the story of `a` need it.',
    );
  });

  test('a proposal can bring a chart', () {
    expect(pieceOf('charts/cups.toml'), (kind: 'chart', title: 'cups'));
    expect(counted(['daily', 'views/week.toml', 'charts/a.toml', 'charts/b.toml']), '1 step, 1 view and 2 charts');
    String of(String is_) => stepWords(step('charts/cups.toml', {'is': is_, 'files': <String>[]}));
    expect([of('new'), of('changed'), of('gone')], ['a new chart on the canvas', 'chart changed', 'goes away']);
  });

  test('the same cards of two views are left out, and others stand next to each other', () {
    final a = card('x', 'a'), b = card('x', 'b'), c = card(null, 'c'), d = card(null, 'd'), e = card('x', 'e');
    List<(String?, String?)> pairs(List<Shown> before, List<Shown> now) => [for (final pair in differing(before, now)) (pair.before?.value, pair.now?.value)];
    expect(pairs([a, b], [b, a]), <Object>[]);
    // Two cards can have one title. The one that stayed is not taken for the earlier one.
    expect(pairs([a, b], [b, e]), [('a', 'e')]);
    expect(pairs([c], [d, a]), [('c', 'd'), (null, 'a')]);
    expect(pairs([a, c], []), [('a', null), ('c', null)]);
  });

  test('a view says what is different besides its cards, and whether they are of now', () {
    final x = card('x', 'daily.cups');
    expect(cardsOf((before: view([x]), now: view([x])), {}).words, startsWith('It has the same cards.'));
    expect(cardsOf((before: view([x]), now: view([x], title: 'Week 1')), {}).words, 'The title was “week” and is now “Week 1”.');
    final fresh = cardsOf((before: null, now: view([x])), {'daily'});
    expect([fresh.words, fresh.pairs.length, fresh.showsOld], [null, 1, true]);
    expect(cardsOf((before: null, now: view([x])), {'other'}).showsOld, false);
    expect(comingOf([step('a'), step('b', {'is': 'gone'}), step('c', {'is_picked': false})]), {'a'});
  });

  test('a result says how it differs in one line', () {
    expect(resultWords(result('same', 'The same')), 'is the same');
    expect(resultWords(result('other', 'a different picture', {'shows': 'picture'})), 'is a different picture');
    expect(resultWords(result('other', 'Another kind of result')), 'is another kind of result');
    expect(resultWords(result('other', 'Not the same')), 'is not the same');
    expect(resultWords(result('values', '', {'before': '19', 'now': '18'})), '19 → 18');
    expect(resultWords(result('table', '1 of 7 rows is different')), ': 1 of 7 rows is different');
    expect(resultWords(result('not_compared', 'new, so there is nothing to compare')), 'is new, so there is nothing to compare');
    expect(resultWords(result('not_compared', 'cannot be compared, because it failed')), 'cannot be compared, because it failed');
  });

  test('a table with a single number is a number', () {
    final then = {'key': <Object>[], 'before': ['9'], 'now': null};
    ProposedResult one({List<int> all = const [1, 1], List<String> columns = const ['cups'], String? now = '4'}) =>
        result('table', '1 of 1 row is new, 1 is gone', {
      'columns': columns, 'rows': [then, {'key': <Object>[], 'before': null, 'now': [now]}], 'more': 0, 'all': all,
    });
    expect(resultWords(one()), '9 → 4');
    expect(hasMore(one()), false);
    // Two rows of many are no single number.
    expect(hasMore(one(all: [100, 100])), true);
    expect(resultWords(one(all: [100, 100])), ': 1 of 1 row is new, 1 is gone');
    expect(resultWords(one(columns: ['cups', 'day'])), ': 1 of 1 row is new, 1 is gone');
    // An empty value has no words of its own here.
    expect(hasMore(one(now: null)), true);
  });

  test('each changed file stands once, below the first step that brings it', () {
    final steps = [
      step('off', {'is_picked': false, 'files': ['both.py']}),
      step('a', {'files': ['a.sql', 'both.py']}),
      step('b', {'files': ['both.py', 'cakrawala.toml']}),
    ];
    final (:of, :rest) = filesOf(steps, [file('a.sql'), file('both.py'), file('cakrawala.toml')]);
    expect({for (final MapEntry(:key, :value) in of.entries) key: [for (final file in value) file.file]}, {'a': ['a.sql', 'both.py'], 'b': <String>[]});
    expect([for (final file in rest) file.file], ['cakrawala.toml']);
  });

  test('a click takes a step out or puts it back', () {
    expect(ticked([], 'a'), ['a']);
    expect(ticked(['b'], 'a'), ['b', 'a']);
    expect(ticked(['a', 'b'], 'a'), ['b']);
  });

  test('after taking it, the way back is said', () {
    const before = {'place': 'old', 'command': 'cp', 'files': 1};
    List<String> words(List<String> files, List<String> added, Json? before) =>
        takenWords(Taken({'files': files, 'new': added, 'before': before, 'earlier': <Json>[], 'is_other': false}));
    expect(words(['a', 'b'], ['b'], before), [
      '`a` and `b` changed.', 'Your version from before is in `old`.', 'To undo this, delete `b`, and copy the rest back:',
    ]);
    expect(words(['b'], ['b'], null), ['`b` changed.', 'To undo this, delete `b`.']);
    expect(words(['a'], [], before).last, 'To undo this, copy it back in a terminal:');
  });

  test('what was left from an interrupted one is said too', () {
    expect(earlierWords(Earlier({'files': ['a.sql', 'b.sql'], 'new': ['b.sql'], 'place': 'old', 'command': 'cp'}), isRefused: false), [
      '`a.sql` and `b.sql` changed already when taking it did not get to its end.',
      'Your version from before that is in `old`.', 'To undo that too, delete `b.sql`, and copy the rest back:',
    ]);
    expect(earlierWords(Earlier({'files': ['a'], 'new': <String>[], 'place': 'old', 'command': null}), isRefused: true), [
      '`a` is still the one of your agent, because taking it did not get to its end.',
      'Your version from before that is in `old`.', 'To undo that, copy it back.',
    ]);
  });

  test('nobody knows the new rights of steps that cannot be taken', () {
    expect(noRightsWords([step('a', {'is_picked': false})]), 'Tick a step to see them.');
    expect(noRightsWords([step('a')]), 'Nobody knows, because these steps do not fit together.');
    expect(noRightsWords([step('a', {'is_picked': false, 'is_free': false})]), 'No step can be taken now.');
  });

  test('new rights are counted, and unknown ones are not taken for none', () {
    List<String> words(Json more) => [for (final line in rightsWords(about(more))) line.text];
    expect(words({}), ['No step can be taken now.']);
    expect(words({'rights': null}), ['None', 'It starts no new program and reads no new file.']);
    expect(words({'rights': {'rows': [<String, Object?>{}], 'rest': <Object>[]}}).first, '1 new thing that it would do on your computer');
    final free = rightsWords(about({'rights': null, 'code': {'steps': ['a'], 'notice': 'Nothing holds it back.'}}));
    const said = ['No new program', 'The code of `a` is different. It runs without another question.', 'Nothing holds it back.'];
    expect([for (final line in free) line.text], said);
    expect([for (final line in free) line.isNamed], [false, true, false]);
  });

  test('other code of a known program is said', () {
    expect(codeWords(['a']), 'The code of `a` is different. It runs without another question.');
    expect(codeWords(['a', 'b']), 'The code of `a` and `b` is different. They run without another question.');
  });

  test('a backtick in a name does not end it', () {
    final parts = listed(['a` b `c', 'd']).split('`');
    expect(parts, hasLength(5));
    expect([for (final part in parts) uncoded(part)], ['', 'a` b `c', ' and ', 'd', '']);
  });

  test('what was written only in part says how to go on', () {
    Half half([Json more = const {}]) => Half({'name': 'robust', 'run': null, 'changed': ['a'], 'same': ['b'], 'new': <String>[], 'before': 'old', ...more});
    expect(halfWords(half()), startsWith('Taking `robust` did not get to its end: `a` changed, but not `b`. Take it again'));
    expect(halfWords(half({'name': 'Run-3', 'run': '3', 'new': ['a']})), matches(r'^Bringing back run 3 .* Delete `a` then\.'));
  });

  test('files that stay are named, but not hundreds of them', () {
    expect(stayWords([]), null);
    expect(stayWords(['a']), startsWith('`a` is not in the proposal, but stays'));
    expect(stayWords('abcdefg'.split('')), startsWith('`a`, `b`, `c`, `d`, `e` and 2 more are not'));
  });

  test('the button says what is taken, and trouble leaves nothing to take', () {
    expect(takeWords(about({})), 'Take it');
    expect(takeWords(about({'steps': [step('a'), step('b', {'is_picked': false})]})), 'Take 1 step');
    expect(Proposed({'name': 'robust', 'trouble': 'It does not fit.'}).whole, null);
    expect(betweenWords(['a', 'b']), 'Not compared, because other steps go on from them: `a`, `b`');
  });
}
