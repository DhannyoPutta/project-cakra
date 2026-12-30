// What somebody wants to see of a table: how it is asked for, and how it is said.

import 'package:cakrawala_app/panel/sift.dart';
import 'package:cakrawala_app/state.dart';
import 'package:flutter_test/flutter_test.dart';

const nothing = Sift();

void main() {
  test('a column sorts up, then down, and then not at all', () {
    final up = nextSort(null, 'a'), down = nextSort(up, 'a');
    expect([up, down, nextSort(down, 'a')], [(column: 'a', isDown: false), (column: 'a', isDown: true), null]);
    expect(nextSort(down, 'b'), (column: 'b', isDown: false));
  });

  test('a table is called like its file or its step', () {
    ({String name, String from}) of(String kind, String? file, [int many = 1]) {
      final results = [for (var i = 0; i < many; i++) {'name': 'result $i'}];
      return tableTitle(Step({'kind': kind, 'name': 'step', 'file': file, 'results': results}), 'first');
    }

    expect(of('data', 'data/2026/visits.csv'), (name: 'visits.csv', from: 'in data/2026'));
    expect(of('data', 'visits.csv'), (name: 'visits.csv', from: ''));
    expect(of('data', null), (name: 'step', from: ''));
    expect(of('sql', 'nodes/step.sql'), (name: 'step', from: 'from nodes/step.sql'));
    expect(of('python', 'step.py', 2), (name: 'first', from: 'from step.py'));
    expect(of('command', null), (name: 'step', from: ''));
  });

  test('the size of a table is said, and with a filter how much of it fits', () {
    Rows table({int moreColumns = 0, int? allRows = 24000, int? fits = 24000}) =>
        Rows({'columns': [{'name': 'a', 'type': 'DATE'}], 'more_columns': moreColumns, 'all_rows': allRows, 'fits': fits});
    expect(sizeWords(nothing, table()), '24,000 rows, 1 column');
    expect(sizeWords(nothing, table(moreColumns: 20)), '24,000 rows, 21 columns');
    expect(sizeWords(const Sift(search: 'a'), table(fits: 7)), '7 of 24,000 rows');
    // Nobody counts a large file only to say it.
    expect(sizeWords(nothing, table(allRows: null)), '1 column');
  });

  test('what somebody can say about a column depends on what is in it', () {
    const all = {
      'BIGINT': 'number', 'DECIMAL(9,2)': 'number', 'DATE': 'day', 'TIMESTAMP_NS': 'day', 'TIMESTAMP WITH TIME ZONE': 'day',
      'VARCHAR': 'values', 'BOOLEAN': 'values', 'TIME': 'values', 'DATE[]': 'values',
    };
    expect({for (final type in all.keys) type: wayOf(type)}, all);
  });

  test('an end counts once it is a whole number or day', () {
    const numbers = {'4,000,000': '4000000', ' -1.5 ': '-1.5', '1e6': '1e6', '': null, '-': null, '4o': null};
    expect({for (final text in numbers.keys) text: endOf(text, 'number')}, numbers);
    const days = {'2026': '2026', '2026-03': '2026-03', '2026-03-01T18:30': '2026-03-01 18:30', '2026-0': null, '1 March': null};
    expect({for (final text in days.keys) text: endOf(text, 'day')}, days);
  });

  test('only what says something is asked', () {
    const filters = [
      Filter('n', 'BIGINT', from: '1,000', to: 'x'),
      Filter('day', 'DATE', to: '2026-0'),
      Filter('shop', 'VARCHAR', among: ['Harbour', null]),
      Filter('note', 'VARCHAR', has: ' rain '),
    ];
    expect(questionOf(const Sift(search: '  ', filters: filters)), {
      'sort': null,
      'search': '',
      'filters': [{'column': 'n', 'from': '1000'}, {'column': 'shop', 'among': ['Harbour', null]}, {'column': 'note', 'has': 'rain'}],
    });
    expect(questionOf(const Sift(sort: (column: 'n', isDown: true)))['sort'], {'column': 'n', 'down': true});
    expect([nothing.isNothing, const Sift(filters: filters).isNothing], [true, false]);
  });

  test('a filter that says nothing any more goes away, and the others keep their place', () {
    const a = Filter('a', 'BIGINT', from: '1'), b = Filter('b', 'BIGINT', to: '2');
    expect(withFilter([], a), [a]);
    final changed = a.copy(from: '3');
    expect(withFilter([a, b], changed), [changed, b]);
    expect(withFilter([a, b], a.copy(from: ' ')), [b]);
    // Nobody wants to see no row at all, but it is what somebody said.
    expect(withFilter([], const Filter('c', 'VARCHAR', among: [])), hasLength(1));
  });

  test('values are taken away and put back one by one', () {
    const all = ['a', 'b', null];
    expect(toggled(all, null, 'a'), ['b', null]);
    expect(toggled(all, ['b', null], null), ['b']);
    expect(toggled(all, ['b'], 'a'), ['a', 'b']);
    expect(toggled(all, ['b', null], 'a'), null);
  });

  test('a filter is said in a few words', () {
    const all = [
      (Filter('n', 'BIGINT', from: '4000000'), 'n: from 4,000,000'),
      (Filter('n', 'BIGINT', from: '1', to: '2'), 'n: 1 to 2'),
      (Filter('day', 'DATE', to: '2026-03'), 'day: up to 2026-03'),
      (Filter('n', 'BIGINT', from: 'x'), 'n: …'),
      (Filter('s', 'VARCHAR', among: ['a', null]), 's: a, empty'),
      (Filter('s', 'VARCHAR', among: ['a', ' ', 'c', 'd']), 's: a, blank text and 2 more'),
      (Filter('s', 'VARCHAR', among: []), 's: none'),
      (Filter('s', 'VARCHAR', has: 'rain'), 's: with “rain”'),
    ];
    for (final (filter, words) in all) {
      expect(filterWords(filter), words);
    }
  });

  test('the question before a large table names what somebody did', () {
    const sort = (column: 'visitors', isDown: false), filter = Filter('shop', 'VARCHAR', among: ['a']);
    expect(deedOf(nothing, const Sift(sort: sort)), (words: 'Sorting by', column: 'visitors', button: 'Sort'));
    expect(deedOf(const Sift(sort: sort), const Sift(sort: sort, filters: [filter])), (words: 'Filtering by', column: 'shop', button: 'Filter'));
    expect(deedOf(nothing, const Sift(search: 'rain')), (words: 'Searching', column: null, button: 'Search'));
  });

  test('a day of the calendar changes only the end that it is for', () {
    const typed = Filter('day', 'TIMESTAMP', from: '2026-01-12 08:15', to: '2026-0');
    expect(withDays(typed, (from: '2026-01-12', to: '2026-01-14')), typed.copy(to: '2026-01-14'));
    expect(withDays(typed, (from: '2026-01-10', to: null)), typed.copy(from: '2026-01-10'));
    final both = typed.copy(to: '2026-01-14 09:00');
    expect(withDays(both, (from: '2026-01-13', to: '2026-01-14')), both.copy(from: '2026-01-13'));
    expect(withDays(both, (from: '2026-01-20', to: null)), both.copy(from: '2026-01-20', to: ''));
  });

  test('the calendar opens near a day that the column has', () {
    final table = Rows({
      'columns': [{'name': 'n', 'type': 'BIGINT'}, {'name': 'day', 'type': 'DATE'}],
      'rows': [['1', null], ['2', '2024-05-06']],
    });
    expect(dayNear(table, 'day'), '2024-05-06');
    expect(dayNear(table, 'gone'), matches(RegExp(r'^\d{4}-\d\d-\d\d$')));
  });

  test('the next rows go below, and only the first page counted them', () {
    Rows page(List<List<String>> rows, int? all) =>
        Rows({'columns': <Object>[], 'more_columns': 0, 'rows': rows, 'has_more': all != null, 'all_rows': all, 'fits': all});
    final both = page([['1'], ['2']], 3).and(page([['3']], null));
    expect(both.rows, [['1'], ['2'], ['3']]);
    expect([both.allRows, both.fits, both.hasMore], [3, 3, false]);
  });
}
