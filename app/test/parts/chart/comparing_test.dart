// The parts that compare, take apart or list: where their marks stand and what they say.

import 'dart:math' as math;

import 'package:cakrawala_app/core/door.dart' show Json;
import 'package:cakrawala_app/parts/chart/figure.dart';
import 'package:cakrawala_app/parts/chart/sheet.dart';
import 'package:flutter_test/flutter_test.dart';

import 'making.dart';
import 'plotted.dart';

const falls = [
  {'series': 2, 'at': 0, 'from': 0, 'to': 100, 'said': [{'name': 'euros', 'value': 100}]},
  {'series': 0, 'at': 1, 'from': 100, 'to': 140, 'said': [{'name': 'More', 'value': 40}]},
  {'series': 1, 'at': 2, 'from': 140, 'to': 110, 'said': [{'name': 'Less', 'value': 30}]},
];
Json falling(List<String> words, [List<Json> all = falls]) => chartWith([{'is': 'falls', 'falls': all}], {
  'across': wordsAxis(words), 'series': [series('More'), series('Less', 'orange'), series('Whole', 'grey')],
});

Json sliced(List<num> values) => chartWith([
  {
    'is': 'slices', 'all': values.fold<num>(0, (sum, one) => sum + one), 'name': 'cups',
    'slices': [for (final (i, value) in values.indexed) {'series': i, 'value': value, 'said': [said('cups', value)]}],
  },
], {'series': [series('Coffee'), series('Tea', 'orange'), series('Other', 'grey')]});

final stages = chartWith([
  {
    'is': 'stages', 'series': 0,
    'lengths': [
      {'up': 0, 'value': 200, 'said': [said('people', 200)]},
      {'up': 1, 'value': 120, 'said': [said('people', {'count': 120, 'all': 200, 'of': 'Came'})]},
      {'up': 2, 'value': 0, 'said': [said('people', {'count': 0, 'all': 120, 'of': 'Paid'})]},
    ],
  },
], {'up': wordsAxis(['Came', 'Paid', 'Came again'])});

Json amount(num value, double strength) => {'is': 'amount', 'value': value, 'strength': strength, 'said': [said('cups', value)]};
const Json none = {'is': 'none'};
final Json table = {
  'is': 'table', 'about': 'cups', 'now': <Json>[], 'left_out': <String>[],
  'heads': [
    {'name': 'drink', 'is_number': false}, {'name': '', 'is_number': false}, {'name': 'cups', 'is_number': true}, {'name': 'All', 'is_number': true, 'is_all': true},
  ],
  'rows': [
    {
      'name': 'Tea', 'kind': 'plain',
      'cells': [{'is': 'bins', 'across': aNumber, 'bins': [{'from': 0, 'to': 2, 'value': 3, 'said': [said('Rows', 3)]}]}, amount(4, 0.5), none],
    },
    {'name': 'Milk', 'kind': 'plain', 'cells': [none, amount(8, 1), none]},
    {'name': 'All', 'kind': 'all', 'cells': [none, {'is': 'value', 'value': 12, 'weight': 'strong'}, none]},
  ],
};
List<String> rowsOf(Json table) => [for (final row in Sheet(table).rows) row.name];

void main() {
  test('a dot stands where its bar would end', () {
    final [bars, dots] = [
      for (final kind in ['lengths', 'drops'])
        drawn(chartWith([
          {'is': kind, 'series': 0, 'lengths': [{'up': 0, 'value': 20, 'said': [said('cups', 20)]}, {'up': 1, 'value': -10, 'said': [said('cups', -10)]}]},
        ], {'up': wordsAxis(['Tea', 'Milk'])})),
    ];
    expect(toldBy(dots), toldBy(bars));
    expect(toldBy(dots), ['Tea, cups 20', 'Milk, cups -10']);
    expect(labelsOf(dots), ['Tea', 'Milk', '20', '-10']);
  });

  test('the line between before and after is orange where it got less', () {
    Json moving(List<(num, num)> all) => chartWith([
      {'is': 'moves', 'moves': [for (final (up, (before, after)) in all.indexed) {'up': up, 'before': before, 'after': after, 'said': [said('Before', before)]}]},
    ], {'up': wordsAxis(['a', 'b', 'c'].take(all.length).toList()), 'series': [series('Before', 'grey'), series('After')]});
    final plot = drawn(moving([(20, 30), (25, 18), (22, 22)]));
    expect([for (final path in pathsOf(plot, 'line')) countOf(path, 'M')], [1, 1]);
    expect(coloursOf(plot, 'line')[1], 'seriesOrange');
    expect(toldBy(plot), ['a, Before 20', 'b, Before 25', 'c, Before 22']);
    // One value has no scale, but a place.
    drawn(moving([(5, 5)]));
  });

  test('a waterfall says how much each step changes', () {
    final plot = drawn(falling(['Start', 'Coffee', 'Rent']));
    expect(labelsOf(plot).sublist(plot.labels.length - 6), ['Start', 'Coffee', 'Rent', '100', '+40', '-30']);
    expect(toldBy(plot), ['Start, euros 100', 'Coffee, More 40', 'Rent, Less 30']);
    // The second one begins where the first one ended.
    final [first, second, third] = boxesOf(plot);
    expect(second.y + second.high, first.y);
    expect(third.y, second.y);
  });

  test('long names below a waterfall stand in two rows, and many are left out', () {
    final long = drawn(falling(['Last year in all', 'Coffee and tea', 'Rent of the shop']));
    final ys = {for (final one in long.labels) if (one.y > long.bottom + 10) one.y};
    expect(ys, hasLength(2));
    expect(ys.every((y) => y <= long.height), isTrue);
    final all = drawn(falling([for (var i = 0; i < 30; i++) 'Step number $i'], [
      for (var at = 0; at < 30; at++) {'series': 0, 'at': at, 'from': at, 'to': at + 1, 'said': <Json>[]},
    ]));
    expect(all.labels.where((one) => one.y > all.bottom + 10).length, lessThan(10));
    // Not only the small ones have a number.
    expect(labelsOf(all), isNot(contains('+1')));
  });

  test('a ring answers on each part and beside each name', () {
    final plot = drawn(sliced([50, 25, 25])), x = plot.labels.first.x, y = plot.height / 2;
    expect(labelsOf(plot), ['100', 'cups', 'Coffee', '50%', 'Tea', '25%', 'Other', '25%']);
    // It begins at the top and goes like a clock: the first half is on the right.
    expect(toldAt(plot, x + 50, y), 'Coffee, cups 50');
    expect(toldAt(plot, x - 35, y + 35), 'Tea, cups 25');
    expect(toldAt(plot, x - 35, y - 35), 'Other, cups 25');
    expect(toldAt(plot, x, y), null);
    expect(toldAt(plot, 250, y), 'Tea, cups 25');
  });

  test('one part is a whole ring, and nothing is no ring', () {
    expect(countOf(pathsOf(drawn(sliced([7]))).first, 'A'), greaterThanOrEqualTo(4));
    expect(whyNot(sliced([0])), isNot('it can be drawn'));
  });

  Json tiles(List<String> words, List<num> values, {int? rest}) => chartWith([
    {
      'is': 'tiles', 'series': 0,
      'tiles': [
        for (final (up, value) in values.indexed) {'up': up, 'value': value, 'strength': value / values.first, 'is_rest': up == rest, 'said': [said('euros', value)]},
      ],
    },
  ], {'up': wordsAxis(words)});

  test('each box of a treemap is as large as its share', () {
    const values = [4820, 2410, 1120, 520, 430];
    final plot = drawn(tiles(['Coffee', 'Cake', 'Tea', 'Juice', 'Water'], values), wide: 304, high: 146);
    final all = values.fold(0, (sum, value) => sum + value);
    for (final (i, hit) in plot.hits().indexed) {
      final (:x, :y, :wide, :high) = hit.area!;
      // With the gap on two sides, they fill everything.
      expect((wide + 2) * (high + 2) / (306 * 148), about(values[i] / all));
      expect(x >= 0 && y >= 0 && x + wide <= 304.001 && y + high <= 146.001, isTrue);
      expect(math.max(wide / high, high / wide), lessThan(3));
    }
    expect(labelsOf(plot).take(2), ['Coffee', '4,820']);
  });

  test('the rest of a treemap is last and grey', () {
    final last = drawnOf(drawn(tiles(['Tea', 'Other'], [10, 30], rest: 1))).last;
    expect((last.kind, last.colour), ('bars', 'seriesGrey'));
  });

  test('a funnel has the share of the step before beside each bar', () {
    final plot = drawn(stages);
    expect(labelsOf(plot), ['Came', '200', 'Paid', '120', '60%', 'Came again', '0', '0%']);
    expect(toldBy(plot)[1], 'Paid, people 120 of 200, Share of Came 60%');
  });

  Json banded(List<String> names, List<Json> bands) =>
      chartWith([{'is': 'bands', 'bands': bands}], {'across': wordsAxis(names), 'series': [series('There', 'calm'), series('Empty', 'orange')]});

  test('a band says which rows it stands for and how many are empty', () {
    final plot = drawn(banded(['day', 'price'], [
      {'first': 1, 'rows': 91, 'empty': [0, 40]}, {'first': 92, 'rows': 91, 'empty': [0, 91]}, {'first': 183, 'rows': 1, 'empty': [0, 0]},
    ]));
    expect(labelsOf(plot), ['day', 'none', 'price', '72%']);
    expect(toldBy(plot)[3], 'price, rows 1 to 91, Empty 40 of 91, Share of these 91 rows 44%');
    expect(toldBy(plot)[5], 'price, row 183, Empty 0 of 1, Share of this row 0%');
    final many = drawn(banded([for (var i = 0; i < 15; i++) 'column $i'], [{'first': 1, 'rows': 3, 'empty': List.filled(15, 1)}]));
    expect(labelsOf(many), isNot(contains('33%')), reason: 'no room for it');
    // A band that is partly empty is neither calm nor as strong as one that is empty.
    expect({...coloursOf(plot)}, hasLength(3));
  });

  test('only what says more can be chosen in a table', () {
    final sheet = Sheet(table);
    expect(keysOf(sheet), ['0-0-0', '0-1', '1-1']);
    expect(toldOf(tellOf(sheet, '0-0-0')!), {'head': 'Tea 0 to 2', 'rows': [{'name': 'Rows', 'words': '3'}]});
    expect(tellOf(sheet, '1-1')!.head, 'Milk, cups');
    expect(tellOf(sheet, '9-9'), null);
  });

  test('a table takes the names, the order and the format of a look', () {
    final got = looked(table, {'names': {'Milk': 'Cow'}, 'order': ['Milk', 'Tea'], 'format': '0.0 l'});
    // What is all of it stays at the end.
    expect(rowsOf(got), ['Cow', 'Tea', 'All']);
    expect([for (final head in Sheet(got).heads) head.name], ['drink', '', 'cups', 'All']);
    expect(tellOf(Sheet(got), '0-1')!.rows.first.words, '8.0 l');
    expect(got['left_out'], isEmpty);
    final less = looked(table, {'order': ['Tea', 'Nobody']});
    expect(rowsOf(less), ['Tea', 'All']);
    expect(less['left_out'], ['only some are shown', 'nothing here is called “Nobody”, only “drink”, “cups”, “All”, “Tea” and “Milk”']);
    expect(looked(table, {'order': ['Nobody']}, isShared: true)['left_out'], isEmpty);
  });

  test('the amounts of a look colour a table', () {
    final cell = Sheet(table).rows[0].cells[1];
    expect(cell.is_, 'amount');
    expect(paintsOf(Sheet(table), night)(cell).fill, isNot(paintsOf(Sheet(looked(table, {'amounts': {'from': 0, 'to': 4}})), night)(cell).fill));
  });

  test('a look reaches the new marks', () {
    final ring = looked(sliced([50, 25, 25]), {'order': ['Tea', 'Coffee'], 'names': {'Tea': 'Green tea'}, 'colours': {'Tea': 'teal'}});
    expect(toldBy(drawn(ring)), ['Green tea, cups 25', 'Coffee, cups 50']);
    expect(Chart(ring).series.first.colour, 'teal');
    expect(labelsOf(drawn(looked(stages, {'names': {'Paid': 'Bought'}})))[2], 'Bought');
    final bands = banded(['day', 'price'], [{'first': 1, 'rows': 4, 'empty': [0, 1]}]);
    expect(labelsOf(drawn(looked(bands, {'order': ['price']}))), ['price', '25%']);
  });
}
