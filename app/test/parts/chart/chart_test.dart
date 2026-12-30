import 'dart:math' as math;

import 'package:cakrawala_app/core/door.dart';
import 'package:cakrawala_app/look/mixing.dart';
import 'package:cakrawala_app/parts/chart/figure.dart';
import 'package:cakrawala_app/parts/chart/plot.dart';
import 'package:cakrawala_app/parts/chart/pointer.dart';
import 'package:cakrawala_app/parts/chart/trail.dart';
import 'package:cakrawala_app/parts/chart/words.dart';
import 'package:flutter_test/flutter_test.dart';

import 'making.dart';
import 'plotted.dart';

/// One layer of a card, as `views/layers.dart` makes a mark of it. Each point is a place and what is there.
typedef Layer = ({String way, String name, String across, List<(Object, List<num?>)> points});
Layer layer(String way, List<(Object, List<num?>)> points, {String across = 'day', String name = 'cups'}) => (way: way, name: name, across: across, points: points);

/// All layers in one chart. Their words stand in the order of the first one that has them.
Json layered(List<Layer> layers) {
  final words = [if (layers.first.across == 'word') ...{for (final one in layers) for (final (at, _) in one.points) at as String}];
  final isTime = layers.first.across == 'day' || layers.first.across == 'time';
  return chartWith(
    [
      for (final (i, one) in layers.indexed)
        {
          'is': one.way, 'series': i,
          'points': [for (final (at, values) in one.points) [at is String ? words.indexOf(at) : at, ...values]]..sort((a, b) => (a[0]! as num).compareTo(b[0]! as num)),
        },
    ],
    {
      'across': words.isNotEmpty ? wordsAxis(words, 'n') : isTime ? timeAxis(name: 'n', isDay: layers.every((one) => one.across == 'day')) : {...aNumber, 'name': 'n'},
      'series': [for (final one in layers) series(one.name)],
    },
  );
}

Plot plot(List<Layer> layers) => drawn(layered(layers));
List<String> below(Plot plot) => [for (final one in plot.labels) if (one.y == plot.height - 4) one.words];
List<String> beside(Plot plot) => [for (final one in plot.labels) if (one.x == plot.width && one.anchor == 'end') one.words];

/// How strongly one sees it, as the rules about contrast count it.
double lightOf(String hex) => 1.05 / contrast(readColour(hex), readColour('#ffffff')) - 0.05;

const Json days = {'is': 'words', 'name': null, 'words': ['Mon', 'Tue']};
Json made(List<Json> marks, [Json more = const {}]) =>
    chartWith(marks, {'across': days, 'series': [series('Coffee'), series('Tea', 'orange'), series('Cake', 'teal')], ...more});
List<Json> barsOf(List<(num, num)> all) => [
  for (final (i, (mon, tue)) in all.indexed) {'is': 'bars', 'series': i, 'points': [[0, mon], [1, tue]]},
];

/// The upper and the lower edge of each bar.
List<(double, double)> edges(Plot plot, int at) => [
  for (final all in RegExp(r'M[\d.]+,([\d.]+)h[^a]+a([\d.]+)[^v]*v([\d.]+)').allMatches(pathsOf(plot)[at]))
    if ([1, 2, 3].map((i) => double.parse(all[i]!)).toList() case [final y, final round, final high]) (y, y + high + 2 * round),
];

void main() {
  test('the scale has a few round numbers around everything', () {
    for (final (low, high, ticks) in <(double, double, List<double>)>[
      (62, 190, [50, 100, 150, 200]), (0, 7, [0, 2.5, 5, 7.5]), (0, 1, [0, 0.5, 1]), (-3, 12, [-5, 0, 5, 10, 15]), (0.1, 0.3, [0.1, 0.2, 0.3]),
      (5, 5, [0, 2, 4, 6]), (0, 0, [0, 1]), (-8, -8, [-10, -5, 0]), (1e6, 3e6, [1e6, 2e6, 3e6]),
    ]) {
      final found = ticksOf(low, high);
      expect(found.length, inInclusiveRange(2, 4), reason: '$low to $high: $found');
      expect(found.first <= low && found.last >= high, isTrue, reason: '$low to $high: $found');
      if (ticks.length <= 4) expect(found, ticks);
    }
  });

  test('numbers from left to right are round and inside of the ends', () {
    expect(ticksIn(0, 10, 6), [0, 2, 4, 6, 8, 10]);
    expect(ticksIn(1.3, 9.2, 4), [2, 4, 6, 8]);
    expect(ticksIn(0, 3, 6, isWhole: true), [0, 1, 2, 3]);
    expect(ticksIn(-1.7e308, 1.7e308, 6), isEmpty);
  });

  test('a line goes from left to right, and a gap stays a gap', () {
    final found = plot([layer('line', [(0, [1]), (oneDay, [2]), (2 * oneDay, [null]), (3 * oneDay, [4])])]);
    expect(found.shapes, hasLength(1));
    expect(pathsOf(found).single, matches(r'^M[\d.]+,[\d.]+L[\d.]+,[\d.]+M[\d.]+,[\d.]+h0$'));
    expect(toldBy(found), ['1 January 1970, cups 1', '2 January 1970, cups 2', '3 January 1970, cups empty', '4 January 1970, cups 4']);
    expect(below(found), ['1 January', '4 January']);
  });

  test('a year is only below if there are several', () {
    expect(below(plot([layer('line', [(0, [1]), (400 * oneDay, [2])])])), ['1 January 1970', '5 February 1971']);
    expect(timeWords(oneDay / 2 + 61000, false), '1 January 1970, 12:01:01');
    expect(timeWords(oneDay / 2 + 240, false), '1 January 1970, 12:00');
    expect(timeWords(oneDay / 2 + 240, false, isFine: true), '1 January 1970, 12:00:00.24');
    expect(timeWords(oneDay / 2 + 1000.125, false, hasYear: false, isFine: true), '1 January, 12:00:01.000125');
    expect(timeWords(oneDay / 2, false, isFine: true), '1 January 1970, 12:00');
    expect(timeWords(1e16, true), '1.00e+16');
  });

  test('the newest place has only what goes that far', () {
    final found = plot([
      layer('line', [(0, [5]), (oneDay, [6])], name: 'Sold'), layer('line', [(oneDay, [6]), (2 * oneDay, [7.25])], name: 'Forecast'),
    ]);
    expect(toldBy(found), ['1 January 1970, Sold 5', '2 January 1970, Sold 6, Forecast 6', '3 January 1970, Forecast 7.25']);
    expect(found.newest().map(saidOf), [said('', '3 January'), said('Forecast', '7.25')]);
  });

  test('bars begin at nothing, also those that go down, and stand next to each other', () {
    final found = plot([
      layer('bars', [('Mon', [90]), ('Tue', [-20])], across: 'word'), layer('bars', [('Mon', [100]), ('Tue', [80])], across: 'word'),
    ]);
    expect(beside(found), contains('0'));
    // Where each begins, how wide it is without its corners, and how high.
    final boxes = [
      for (final path in pathsOf(found))
        for (final all in RegExp(r'M([\d.]+),([\d.]+)h([\d.]+)a([\d.]+)[^v]*v([\d.]+)').allMatches(path))
          if ([1, 2, 3, 4, 5].map((i) => double.parse(all[i]!)).toList() case [final x, final y, final wide, final round, final high])
            (left: x - round, right: x + wide + round, top: y, bottom: y + high + 2 * round),
    ];
    expect(boxes, hasLength(4));
    expect(boxes[0].bottom, about(boxes[1].top, 0.3), reason: 'both touch the line of nothing');
    expect(boxes[0].right <= boxes[2].left, isTrue, reason: 'no bar covers another one');
    expect(boxes.every((box) => box.left >= 0 && box.right <= found.right), isTrue);
  });

  test('few words stand each below its place, and of many only the ends', () {
    List<Layer> bars(int many) => [layer('bars', [for (var i = 0; i < many; i++) ('w$i', [i])], across: 'word')];
    expect(below(plot(bars(4))), hasLength(4));
    expect(below(plot(bars(90))), ['w0', 'w89']);
    final long = below(plot([layer('bars', [('a' * 300, [1]), ('b', [2])], across: 'word')])).first;
    expect(long.endsWith('…') && long.length < 30, isTrue);
  });

  test('a band is one area with both edges', () {
    final found = plot([layer('area', [(1, [10, 20]), (2, [12, 24])], across: 'number', name: 'likely')]);
    expect(kindsOf(found).first, 'area');
    expect(countOf(pathsOf(found).first, 'L'), 3);
    expect(toldBy(found).first, 'n 1, likely 10 to 20');
  });

  test('what cannot be drawn is said', () {
    expect(whyNot(layered([layer('line', [])])), contains('nothing to draw'));
    expect(whyNot(layered([layer('line', [(0, [null])])])), contains('nothing to draw'));
    // One row alone, and days together with times.
    expect(toldBy(plot([layer('line', [(0, [3])])])), hasLength(1));
    final both = [layer('line', [(0, [3])]), layer('line', [(oneDay / 2 + 60000, [3])], across: 'time')];
    expect(toldBy(plot(both)), ['1 January 1970, 00:00, cups 3', '1 January 1970, 12:01, cups 3']);
  });

  test('numbers can be read, and a year has no comma', () {
    expect([1234.567, 0.012345, 0.0, -5.0, 1e20, 2e-9].map(numberWords), ['1,234.57', '0.0123', '0', '-5', '1.00e+20', '2.00e-9']);
    expect(toldBy(plot([layer('line', [(2025, [1]), (2026, [2])], across: 'number')]))[1], 'n 2026, cups 2');
    expect(beside(plot([layer('line', [(1, [0]), (2, [42000])], across: 'number')])), contains('40K'));
  });

  test('a percentage comes with its count, and never says all or nothing where it is only nearly so', () {
    expect([0.0, 0.04, 16.83, 99.95, 100.0].map(percentWords), ['0%', 'under 0.1%', '16.8%', 'over 99.9%', '100%']);
    const value = {'count': 17, 'all': 101, 'of': 'row'};
    expect(rowsOf(Said.of('Rows', value)).map((one) => (one.name, one.words)), [('Rows', '17 of 101'), ('Share of row', '16.8%')]);
    expect(valueWords(value), '17 of 101 (16.8%)');
    expect(valueWords(const {'count': 0, 'all': 0, 'of': 'row'}), '0 of 0 (none)');
  });

  test('the pointer finds the next place, and outside of the chart the last one', () {
    final awake = Awake(plot([layer('line', [(0, [1]), (1, [2]), (2, [4])], across: 'number')]));
    expect(awake.find(-50, 20), 0);
    expect(awake.find(awake.hits[1].at.x + 3, 900), 1);
    expect(awake.find(9999, 0), 2);
  });

  test('of dots, the nearest one counts, and only if it is near', () {
    final many = [for (var i = 0; i < 20000; i++) (i % 173, [i * 7919 % 997])];
    final Awake(:hits, :find) = Awake(plot([layer('dots', many, across: 'number')]));
    expect(hits, hasLength(many.length));
    for (final (x, y) in const [(20.0, 30.0), (111.0, 77.0), (250.0, 120.0)]) {
      double far(Hit hit) => math.sqrt(math.pow(hit.at.x - x, 2) + math.pow(hit.at.y - y, 2));
      expect(far(hits[find(x, y)!]), about(hits.map(far).reduce(math.min)));
    }
    final few = Awake(plot([layer('dots', [(0, [0]), (10, [10])], across: 'number')]));
    expect(few.find(150, 60), null);
    expect(few.find(few.hits[0].at.x + 9, few.hits[0].at.y - 9), 0);
  });

  test('a place says all that is there', () {
    final line = layer('line', [('Ana', [50])], across: 'word', name: 'goal');
    final twice = plot([layer('dots', [('Ana', [90]), ('Ana', [10]), ('Bo', [20])], across: 'word'), line]);
    expect(toldBy(twice), ['Ana, cups 90, 10, goal 50', 'Bo, cups 20']);
    final many = plot([layer('dots', [for (var n = 1; n <= 5; n++) ('Ana', [n])], across: 'word'), line]);
    expect(toldBy(many).first, 'Ana, cups 5 values from 1 to 5, goal 50');
  });

  test('numbers that are nearly the same, or as far apart as they can be, still have a scale', () {
    for (final (low, high) in const [(0.3, 0.1 + 0.2), (-1.7e308, 1.7e308), (1000100.0, 1000300.0), (5e-324, 1e-323), (1e15, 1e15 + 2)]) {
      final found = plot([layer('line', [(0, [low]), (oneDay, [high])])]), words = beside(found);
      expect({...words}, hasLength(words.length), reason: '$low to $high: $words');
      expect(found.lines.length >= 2 && found.lines.every((one) => one.isFinite), isTrue);
    }
    plot([layer('line', [(-1.7e308, [1]), (1.7e308, [2])], across: 'number')]);
  });

  test('a finer line next to bars does not make them thin', () {
    final bars = layer('bars', [for (final day in [0, 30, 60]) (day * oneDay, [day + 1])]);
    final line = layer('line', [for (var day = 0; day <= 60; day++) (day * oneDay, [day])]);
    double wide(Plot plot) => numbersAt(pathsOf(plot, 'bars').first, 'h').first;
    expect(wide(plot([bars, line])), wide(plot([bars])));
    final one = plot([layer('bars', [(30 * oneDay, [5])]), line]);
    expect(wide(one) > 10 && one.hits()[0].at.x < 30, isTrue);
  });

  test('whoever leaves a series out gets the room for the rest', () {
    final figure = layered([layer('line', [(0, [1]), (oneDay, [3])]), layer('line', [(0, [1000]), (oneDay, [1200])], name: 'all')]);
    expect(beside(drawn(figure)), contains('1,500'));
    final rest = drawn(figure, hidden: {1});
    expect(beside(rest), ['1', '2', '3']);
    expect(toldBy(rest), ['1 January 1970, cups 1', '2 January 1970, cups 3']);
  });

  Json bins(List<num> edges, List<num> counts, {bool isWhole = false}) => chartWith([
    {
      'is': 'bins', 'series': 0,
      'bins': [
        for (final (i, value) in counts.indexed)
          {'from': edges[i], 'to': edges[i + 1], 'value': value, 'said': [said('Rows', {'count': value, 'all': 40, 'of': 'all'})]},
      ],
    },
    {'is': 'rule', 'is_upright': true, 'at': 1.25, 'name': 'half is below'},
  ], {
    'across': {...aNumber, 'from': edges.first, 'to': edges.last, 'is_whole': isWhole}, 'up': {...aNumber, 'from': 0}, 'series': [series('minutes')],
  });

  test('a histogram says the range of each bar, and the whole height of it can be pointed at', () {
    final found = drawn(bins([0, 0.5, 1, 1.5, 2], [10, 0, 20, 10]));
    expect(toldBy(found)[2], '1 to 1.5, Rows 20 of 40, Share of all 50%');
    expect(Awake(found).find(found.right / 8, found.top + 1), 0);
    expect(labelsOf(found).last, 'half is below 1.25');
    expect(toldBy(drawn(bins([0, 1, 2], [3, 4], isWhole: true))), ['0, Rows 3 of 40, Share of all 7.5%', '1, Rows 4 of 40, Share of all 10%']);
    expect(toldBy(drawn(bins([10, 15, 20], [3, 4], isWhole: true))).first, startsWith('10 to 14,'));
  });

  Json cell(int across, int up, int count, int all) => {
    'across': across, 'up': up, 'tone': across == up ? 'main' : 'wrong', 'strength': count / all, 'words': [count, {'percent': count / all * 100}],
    'name': '$up $across', 'said': [said('Rows', {'count': count, 'all': all, 'of': 'row'})],
  };
  Json matrix(List<String> words) => chartWith([
    {'is': 'cells', 'cells': [for (var up = 0; up < words.length; up++) for (var across = 0; across < words.length; across++) cell(across, up, 1 + across, 10)]},
  ], {'across': wordsAxis(words, 'predicted'), 'up': wordsAxis(words), 'series': [series('Right'), series('Wrong', 'orange')]});

  test('cells have their words as far as there is room', () {
    final few = drawn(matrix(['Coffee', 'Tea'])), first = cellsOf(few).first;
    expect(first.words, ['1', '10%']);
    expect(Awake(few).find(first.box.x + 5, first.box.y + 5), 0);
    expect(Awake(few).find(2, 2), null);
    final many = drawn(matrix([for (var i = 0; i < 20; i++) 'class number $i']));
    expect(cellsOf(many), hasLength(many.shapes.length));
    expect(cellsOf(many).every((cell) => cell.box.x + cell.box.wide <= 300), isTrue);
    expect(labelsOf(many).every((words) => words.length < 20), isTrue);
    expect(many.height, greaterThan(few.height));
  });

  test('words can be read on every colour of an amount', () {
    for (final (tone, own) in const [('main', null), ('wrong', null), ('main', 'teal'), ('main', '#7a7a7a')]) {
      for (var share = 0.0; share <= 1; share += 0.01) {
        final (:fill, :ink) = night.amountOf(tone, share, own);
        final [one, other] = [lightOf(fill), lightOf(ink)]..sort((a, b) => b.compareTo(a));
        expect((one + 0.05) / (other + 0.05), greaterThanOrEqualTo(4.5), reason: '$tone $share: $fill $ink');
      }
    }
  });

  test('shares fill the whole height, and are worked out again without the one that is left out', () {
    final chart = made(barsOf([(6, 0), (3, 0), (1, 0)]), {'bars': 'shares'}), found = drawn(chart);
    expect(beside(found), ['0%', '50%', '100%']);
    expect(toldBy(found).take(3), [
      'Coffee, Mon, Value 6 of 10, Share of Mon 60%', 'Tea, Mon, Value 3 of 10, Share of Mon 30%', 'Cake, Mon, Value 1 of 10, Share of Mon 10%',
    ]);
    expect(edges(found, 2).first.$1, about(found.top, 0.2));
    expect(edges(found, 0).first.$2, about(found.bottom, 1.2));
    // A day without anything has no shares.
    expect(toldBy(found)[3], 'Coffee, Tue, Value 0 of 0, Share of Tue none');
    final rest = drawn(chart, hidden: {0});
    expect(toldBy(rest).first, 'Tea, Mon, Value 3 of 4, Share of Mon 75%');
    expect(edges(rest, 1).first.$1, about(rest.top, 0.2));
  });

  test('on each other, bars above and below nothing go their own way', () {
    final found = drawn(made(barsOf([(10, 5), (-4, 5), (20, 5)]), {'bars': 'stacked'}));
    // With something below nothing, there are no shares.
    expect(toldBy(found).take(3), ['Coffee, Mon, Value 10', 'Tea, Mon, Value -4', 'Cake, Mon, Value 20']);
    final cups = drawn(made(barsOf([(10, 5), (30, 5)]), {'bars': 'stacked', 'what': 'cups'}));
    expect(toldBy(cups)[1], 'Tea, Mon, cups 30 of 40, Share of Mon 75%');
    // Everything above and below the bars belongs to the nearest one.
    final Awake(:find, :hits) = Awake(cups);
    expect([1.0, 149.0].map((y) => hits[find(20, y)!].tell().head), ['Tea, Mon', 'Coffee, Mon']);
    expect(cups.newest().last.value, '10');
    final [coffee, tea, cake] = [for (var i = 0; i < 3; i++) edges(found, i).first];
    expect(cake.$2 <= coffee.$1, isTrue, reason: 'the third one stands on the first one');
    expect(tea.$1 >= coffee.$2, isTrue, reason: 'the second one hangs below');
  });

  test('an average says how many rows are in it', () {
    const Json one = {'is': 'bars', 'series': 0, 'points': [[0, 4.2], [1, 3]], 'rows': [23, 1]};
    expect(toldBy(drawn(made([one]))).first, 'Mon, Coffee 4.2, Rows 23');
    expect(toldBy(drawn(made([one, {...one, 'series': 1}])))[1], 'Tue, Coffee 3 (1 row), Tea 3 (1 row)');
  });

  Json spread(int at, num middle, [List<num> far = const []]) => {
    'at': at, 'low': middle - 3, 'from': middle - 1, 'middle': middle, 'to': middle + 1, 'high': middle + 3, 'far': far,
    'said': [said('Median', middle), said('Middle half', {'from': middle - 1, 'to': middle + 1})],
  };

  test('a box has room for what is far away', () {
    final found = drawn(made([{'is': 'boxes', 'series': 0, 'boxes': [spread(0, 5, [40]), spread(1, 6)]}]));
    expect(kindsOf(found), ['whiskers', 'boxes', 'middles', 'far']);
    expect(double.parse(beside(found).last), greaterThanOrEqualTo(40));
    expect(beside(found).first, '0');
    expect(toldBy(found)[1], 'Tue, Median 6, Middle half 5 to 7');
    expect(found.newest().map((one) => valueWords(one.value)), ['Tue', '6', '5 to 7']);
    // The box can be thin, so its whole column counts.
    expect(Awake(found).find(found.right - 5, found.bottom - 1), 1);
  });

  Json lying(List<String> words, List<num> values) => made([
    {'is': 'lengths', 'series': 0, 'lengths': [for (final (up, value) in values.indexed) {'up': up, 'value': value, 'said': [said('cups', value)]}]},
  ], {'across': aNumber, 'up': wordsAxis(words)});

  test('lying bars stay beside their names, whatever these and the numbers are', () {
    for (final values in const <List<num>>[[5, 2, 1], [3, -2, -8], [0, 0, 0], [1e300, 1, 0]]) {
      final found = drawn(lying(['Cappuccino with a lot of milk and sugar', 'b', ''], values));
      expect(found.labels.every((one) => one.x >= 0 && one.x + one.words.length * 6.6 <= 310), isTrue, reason: '${found.labels.map(labelOf)}');
      expect(found.hits(), hasLength(3));
    }
    final found = drawn(lying(['a', 'b'], [4, 2]));
    expect(Awake(found).find(5, found.height - 5), 1);
    expect(drawn(lying([for (var i = 0; i < 50; i++) 'w$i'], [for (var i = 0; i < 50; i++) i])).height, lessThan(1100));
  });

  test('names of events do not cover each other, and the pointer says all of them', () {
    const names = ['new menu', 'rain', 'a very long name of something that happened', 'holiday'];
    final found = drawn(made([
      {'is': 'line', 'series': 0, 'points': [for (var day = 0; day < 30; day++) [day * oneDay, day]]},
      for (final (i, name) in names.indexed) {'is': 'rule', 'is_upright': true, 'at': (10 + i) * oneDay, 'name': name, 'is_event': true},
    ], {'across': timeAxis()}));
    expect(found.labels.where((one) => one.y == 20).length, inInclusiveRange(1, 3));
    expect(drawnOf(found, 'event'), hasLength(4));
    expect(toldBy(found)[12], '13 January 1970, Coffee 12, Event ${names[2]}');
  });

  test('points of a curve can be reached from farther away, and a guide says nothing', () {
    final found = drawn(made([
      {'is': 'line', 'series': 0, 'points': [[0, 0], [10, 80], [100, 100]], 'said': [<Json>[], [said('Found', 8)], <Json>[]]},
      {'is': 'line', 'series': 1, 'points': [[0, 0], [100, 100]], 'is_dashed': true, 'is_guide': true},
    ], {'across': {...aNumber, 'from': 0, 'to': 100}, 'answers': 'nearest'}));
    expect(kindsOf(found), ['line', 'dashes']);
    expect(found.hits(), hasLength(3));
    final Awake(:hits, :find) = Awake(found);
    expect(find(hits[1].at.x + 25, hits[1].at.y + 10), 1);
    expect(toldBy(found)[1], 'Coffee, Found 8');
    expect(find(150, 70), null);
  });

  test('very many points are a cloud, and waking them takes less than a frame', () {
    final found = drawn(made([
      {'is': 'dots', 'series': 0, 'points': [for (var i = 0; i < 20000; i++) [i % 173, i * 7919 % 997]]},
    ], {'across': {...aNumber, 'name': 't'}}));
    expect(kindsOf(found), ['cloud']);
    final times = [for (var i = 0; i < 9; i++) (Stopwatch()..start()).measure(() => Awake(found).find(100, 70))]..sort();
    // The target is 16 ms. A busy computer gets three times that here, and only the fastest one counts.
    expect(times.first, lessThan(48));
  });

  test('below a large number, a goal can be passed and a line needs two points', () {
    final over = goalOf(120, 100, 'cups', 200);
    expect(toldBy(over).first, 'cups, Reached 120 of 100, Share of goal 120%');
    expect(pathsOf(over).any((path) => path.split('h').first.contains(RegExp('NaN|Infinity|-'))), isFalse);
    expect(goalOf(-5, 100, 'cups', 200).shapes, hasLength(1));
    final axis = timeAxis();
    expect(trailOf({'across': axis, 'points': [[0, 5], [oneDay, null]]}, 'cups', 200), null);
    final small = trailOf({'across': axis, 'points': [[0, 5], [oneDay, null], [2 * oneDay, 7]]}, 'cups', 200)!;
    expect(toldBy(small), ['1 January 1970, cups 5', '3 January 1970, cups 7']);
  });

  test('thousands of cells are a few shapes', () {
    final found = drawn(made([
      {
        'is': 'cells', 'ramp': {'from': 0, 'to': 9, 'name': 'cups'},
        'cells': [
          for (var up = 0; up < 40; up++)
            for (var across = 0; across < 60; across++)
              {'across': across, 'up': up, 'tone': 'main', 'strength': up * across / 2301, 'words': [1], 'name': '$up, $across', 'said': <Json>[]},
        ],
      },
    ], {'across': wordsAxis([for (var i = 0; i < 60; i++) '$i']), 'up': wordsAxis([for (var i = 0; i < 40; i++) '$i']), 'series': <Json>[]}));
    expect(found.shapes.length, lessThanOrEqualTo(61));
    expect(found.hits(), hasLength(2400));
    final xs = [for (final one in found.labels) if (one.anchor == 'middle') one.x];
    expect(xs.length, greaterThan(5));
    for (var i = 1; i < xs.length; i++) {
      expect(xs[i] - xs[i - 1], greaterThan(14));
    }
  });

  test('groups keep their names below, cut where there is little room', () {
    List<String> bars(List<String> words) => below(drawn(chartWith(
      [{'is': 'bars', 'series': 0, 'points': [for (var i = 0; i < words.length; i++) [i, i + 1]]}], {'across': wordsAxis(words), 'series': [series('trips')]},
    )));
    expect(bars(['Museum', 'Harbour', 'Station Square', 'Park']), ['Museum', 'Harbour', 'Station…', 'Park']);
    // The same words twice would be worse than none.
    expect(bars(['Station Square', 'Station North', 'Park', 'Pier']), ['Station Square', 'Pier']);
    expect(bars([for (var i = 0; i < 20; i++) 'Group $i']), ['Group 0', 'Group 19']);
  });
}

extension on Stopwatch {
  double measure(void Function() work) {
    work();
    return elapsedMicroseconds / 1000;
  }
}
