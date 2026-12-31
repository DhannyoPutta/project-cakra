// What the app says about earlier runs.

import 'package:cakrawala_app/compare/different.dart';
import 'package:cakrawala_app/core/door.dart';
import 'package:cakrawala_app/history/history.dart';
import 'package:cakrawala_app/state.dart';
import 'package:flutter_test/flutter_test.dart';

import '../cafe.dart';

final now = DateTime(2026, 12, 27, 22);
double at(int year, int month, int day, int hour, int minute) => DateTime(year, month, day, hour, minute).millisecondsSinceEpoch / 1000;
Json past(int id, [double? time]) =>
    {'id': id, 'at': time ?? at(2026, 12, 27, 15, 41), 'took': '4 s', 'grade': 'light', 'has_star': false, 'is_kept': false};
Json row(int id, [double? time]) => {...past(id, time), 'is_now': false, 'changes': <Object>[], 'bad': <String>[], 'values': <Object>[]};
const room = {'taken': '2 MB', 'stars': null, 'limit': '5 GB', 'is_over': false};
Json listJson(List<int> ids, {bool hasMore = false}) =>
    {'runs': [for (final id in ids) row(id)], 'has_more': hasMore, 'count': 9, 'was_cleared': false, 'is_whole': true, 'room': room};
PastList list(List<int> ids, {bool hasMore = false}) => PastList(listJson(ids, hasMore: hasMore));
List<int> idsOf(PastList list) => [for (final run in list.runs) run.id];

void main() {
  test('a time says the day as one would say it', () {
    expect(whenOf(at(2026, 12, 27, 0, 5), now).whole, '00:05 today');
    expect(whenOf(at(2026, 12, 27, 0, 5), now).short, '00:05');
    expect(whenOf(at(2026, 12, 26, 23, 59), now).whole, '23:59 yesterday');
    expect(whenOf(at(2026, 12, 20, 9, 7), now).whole, '09:07 on 20 December');
    expect(whenOf(at(2025, 12, 20, 9, 7), now).short, '09:07 on 20 December 2025');
  });

  test('runs stand under their day', () {
    final runs = [PastRow(row(3)), PastRow(row(2, at(2026, 12, 26, 9, 0))), PastRow(row(1, at(2026, 12, 26, 8, 0)))];
    final days = byDay(runs, now);
    expect([for (final day in days) day.day], ['Today', 'Yesterday']);
    expect([for (final day in days) [for (final run in day.runs) run.id]], [[3], [2, 1]]);
  });

  test('older runs that are shown stay when newer ones come', () {
    final old = longer(list([5, 4], hasMore: true), list([3, 2], hasMore: true));
    expect(idsOf(old), [5, 4, 3, 2]);
    final next = joined(old, list([6, 5], hasMore: true));
    expect(idsOf(next), [6, 5, 4, 3, 2]);
    expect(next.hasMore, isTrue);
    // So many are new that nobody knows what is between them.
    expect(idsOf(joined(old, list([9, 8], hasMore: true))), [9, 8]);
    expect(idsOf(joined(old, list([1]))), [1]);
    expect(idsOf(joined(null, list([2, 1]))), [2, 1]);
  });

  test('the room says what is there and what may be', () {
    String words(Json more) => roomWords(PastList({...listJson([]), 'count': 3, 'room': {...room, ...more}}));
    expect(words({}), '3 runs, 2 MB of 5 GB');
    expect(words({'stars': '1 MB'}), '3 runs, 2 MB of 5 GB, 1 MB of it for runs with a star');
    expect(words({'limit': null}), '3 runs, 2 MB, without a limit');
  });

  test('a step says how it went', () {
    Standing standing(String how, String word, String more) => Standing({'is': how, 'word': word, 'more': more});
    expect(howItWent(standing('up_to_date', 'done', '4 s')), 'It ran and took 4 s.');
    expect(howItWent(standing('up_to_date', 'unchanged', '')), 'Its earlier result still fit, so it did not run.');
    expect(howItWent(standing('failed', 'failed', 'after 2 s')), 'Failed: after 2 s.');
    expect(howItWent(standing('inside', '', 'runs inside total')), 'It runs inside total, so it had no result of its own.');
    final step = Step({'standing': standing('up_to_date', 'done', '4 s').json, 'results': <Object>[]});
    expect(whyNothingThen(step), 'The history does not keep this result any more.');
  });

  final back = {
    'id': 'x', 'run': past(1), 'changed': <String>[], 'new': <String>[], 'cards': 0,
    'stays': <String>[], 'missing': <String>[], 'fits': null, 'is_empty': false,
  };

  test('bringing back says all that will be different', () {
    const fits = '3 saved results fit again, so nothing has to run';
    expect(backWords(Back({...back, 'changed': ['a.sql'], 'fits': fits})), [
      '`a.sql` gets its old text. 3 saved results fit again, so nothing has to run.',
    ]);
    expect(backWords(Back({...back, 'wires': 2})), ['Wires that had a colour then get it back.']);
    expect(backWords(Back({...back, 'changed': ['a', 'b', 'c'], 'new': ['d'], 'cards': 2, 'stays': ['e'], 'missing': ['f', 'g']})), [
      '`a`, `b` and `c` get their old texts. `d` is not there now and comes back. The cards go back to where they were.',
      '`e` is newer than this run and stays.',
      '`f` and `g` are not in the history, so they stay as they are.',
    ]);
    expect(backWords(Back({...back, 'is_empty': true})).single, contains('nothing to bring back'));
  });

  test('the same project gives nothing to compare', () {
    final value = {'step': 'a', 'result': 'output', 'before': '1', 'now': '1', 'is_same': true};
    final same = {'files': <Object>[], 'results': <Object>[], 'values': [value], 'has_mistakes': false};
    expect(Compared(same).isAllSame, isTrue);
    expect(Compared({...same, 'values': [{...value, 'now': '2', 'is_same': false}]}).isAllSame, isFalse);
    expect(resultName('a', null), 'a');
    expect(resultName('a', 'best'), 'a.best');
  });

  test('a run that never ended says whether it still runs', () {
    PastRow run(Json more) => PastRow({...row(1), ...more});
    expect(costOf(run({}), isRunning: true), (words: '4 s', tone: null, grade: 'light'));
    expect(costOf(run({'took': null}), isRunning: true)!.words, 'running');
    expect(costOf(run({'took': null}), isRunning: false)!.words, 'broke off');
    expect(costOf(run({'is_kept': true, 'took': null}), isRunning: false), null);
    expect(noRunsWords(PastList({...listJson([]), 'was_cleared': true})), endsWith('The history was cleared, and nothing has run since.'));
  });

  test('the run that shows can be compared, also if it is too old for the list', () {
    final then = Then({...cafeState().json, 'past': past(2, at(2020, 1, 5, 9, 7))}), all = comparable(list([5, 4]), then);
    expect([for (final run in all) run.id], [5, 4, 2]);
    expect(comparable(list([5, 2]), then).length, 2);
    expect([nameOfRun(2, all), nameOfRun(null, all), nameOfRun(9, all)], ['09:07 on 5 January 2020', 'Now', 'Run 9']);
    expect((thenOf(then)?.past.id, thenOf(cafeState())), (2, null));
  });
}
