// The marks of charts about relations and models.

import 'package:cakrawala_app/core/door.dart' show Json;
import 'package:cakrawala_app/parts/chart/plot.dart';
import 'package:cakrawala_app/parts/chart/pointer.dart';
import 'package:flutter_test/flutter_test.dart';

import 'making.dart' hide drawn;
import 'making.dart' as making;

final Json number = {...aNumber, 'name': 'x'};
Json chart(List<Json> marks, [Json more = const {}]) =>
    chartWith(marks, {'across': number, 'up': number, 'series': [series('New'), series('Old', 'grey')], ...more});
Plot drawn(Json chart, {Set<int> hidden = const {}}) => making.drawn(chart, wide: 330, high: 162, hidden: hidden);
Plot lookedAt(Json chart, Json look) => drawn(looked(chart, look));

final compared = chart([
  {'is': 'lengths', 'series': 0, 'lengths': [{'up': 0, 'value': 0.8, 'said': [said('New', 0.8)]}, {'up': 1, 'value': 0.5, 'said': [said('New', 0.5)]}]},
  {'is': 'lengths', 'series': 1, 'lengths': [{'up': 0, 'value': 0.6, 'said': [said('Old', 0.6)]}, {'up': 1, 'value': 0.7, 'said': [said('Old', 0.7)]}]},
], {'across': {...number, 'from': 0, 'to': 1}, 'up': wordsAxis(['Right', 'Recall'])});

void main() {
  test('a correlation is orange below zero, blue above, and says its number', () {
    Json cell(int up, int across, num value) => {
      'up': up, 'across': across, 'tone': 'main', 'strength': (value + 1) / 2, 'words': [value], 'name': '${'abc'[up]} and ${'abc'[across]}',
      'said': [said('Correlation', value)],
    };
    final plain = chart([
      {'is': 'cells', 'cells': [cell(0, 0, 1), cell(1, 0, -1), cell(2, 0, 0.9161), cell(2, 1, 0)], 'ramp': {'from': -1, 'to': 1, 'middle': 0, 'name': ''}},
    ], {'across': wordsAxis(['a', 'b', 'c']), 'up': wordsAxis(['a', 'b', 'c']), 'series': <Json>[]});
    List<String> fills(Plot plot) => [for (final cell in cellsOf(plot)) cell.paint.fill];
    expect(fills(drawn(plain)), ['#3987e5', '#e8794c', '#3980d6', '#383838']);
    expect(cellsOf(drawn(plain)).map((cell) => cell.words.first), ['1', '-1', '0.92', '0.00']);
    expect(toldBy(drawn(plain))[2], 'c and a, Correlation 0.916');
    // Other colours still have their middle at zero.
    final green = fills(lookedAt(plain, {'amounts': {'colour': 'green'}}));
    expect(green[0] != '#3987e5' && green[1] != green[0] && green[3] != green[2], isTrue);
    expect(cellsOf(lookedAt(plain, {'format': '0.0'}))[2].words.first, '0.9');
  });

  test('small charts have each row in every pair, and bars where a column meets itself', () {
    List<Json> bins(List<int> values) => [for (final (i, value) in values.indexed) {'from': i, 'to': i + 1, 'value': value, 'said': [said('Rows', value)]}];
    final plain = chart([
      {'is': 'pairs', 'series': 0, 'columns': [{'name': 'a', 'bins': bins([1, 2])}, {'name': 'b', 'bins': bins([3, 0])}], 'rows': [[0, 0], [2, 1], [1, null]]},
    ], {'across': wordsAxis(['a', 'b']), 'up': wordsAxis(['a', 'b'])});
    expect(toldBy(drawn(plain)), ['a 0 to 1, Rows 1', 'a 1 to 2, Rows 2', 'b 0, a 0', 'b 1, a 2', 'a 0, b 0', 'a 2, b 1', 'b 0 to 1, Rows 3', 'b 1 to 2, Rows 0']);
    final hits = drawn(plain).hits();
    // A higher number is higher up, and more to the right.
    expect(hits[3].at.x > hits[2].at.x && hits[3].at.y < hits[2].at.y, isTrue);
    expect(hits.every((hit) => hit.at.x >= 0 && hit.at.x <= 330 && hit.at.y >= 0 && hit.at.y <= 146), isTrue);
    expect(labelsOf(lookedAt(plain, {'names': {'a': 'Cups'}})), ['Cups', 'b']);
  });

  test('lying bars of two series stand below each other in their row', () {
    final plot = drawn(compared), boxes = boxesOf(plot);
    expect(toldBy(plot), ['Right, New 0.8', 'Right, Old 0.6', 'Recall, New 0.5', 'Recall, Old 0.7']);
    for (final (i, box) in boxes.skip(1).indexed) {
      expect(boxes[i].y + boxes[i].high, lessThan(box.y));
    }
    // The scale ends where the axis does, and not with the longest bar.
    expect(boxes[0].wide / boxes[3].wide, about(0.8 / 0.7));
    expect(labelsOf(plot).where((words) => words == 'Right'), hasLength(1));
    final awake = Awake(plot);
    expect(boxes.map((box) => awake.find(box.x + 200, box.y + box.high / 2)), [0, 1, 2, 3]);
    // Without one of them, the other one has the row for itself.
    expect(toldBy(drawn(compared, hidden: {0})), ['Right, Old 0.6', 'Recall, Old 0.7']);
  });

  test('the range of a lying bar goes along with it, and its number stands behind both', () {
    final plain = chart([
      {'is': 'lengths', 'series': 0, 'lengths': [{'up': 0, 'value': 3, 'said': <Json>[]}, {'up': 1, 'value': -2, 'said': <Json>[]}]},
      {'is': 'reaches', 'reaches': [{'up': 0, 'from': 2, 'to': 5}, {'up': 1, 'from': -3, 'to': -1}]},
    ], {'up': wordsAxis(['a', 'b']), 'series': [series('n')]});
    List<List<double>> endsOf(Plot plot) => [
      for (final all in RegExp(r'M([\d.]+),([\d.]+)H([\d.]+)').allMatches(pathsOf(plot, 'reaches').first)) [for (var i = 1; i <= 3; i++) double.parse(all[i]!)],
    ];
    final ends = endsOf(drawn(plain));
    expect(ends, hasLength(2));
    expect(drawn(plain).labels.firstWhere((one) => one.words == '3').x, about(ends[0][2] + 6, 0.1));
    // Turned around, each range is still at its own bar.
    final turned = endsOf(lookedAt(plain, {'order': ['b', 'a']}));
    expect(turned.firstWhere((one) => one[0] == ends[0][0])[1], ends[1][1]);
  });

  Json bubble(num at, num value, num size, [String name = '']) => {'at': at, 'value': value, 'size': size, 'name': name};

  test('the area of a circle is the amount, all of it is inside, and the smallest one below the pointer counts', () {
    const long = 'A very long name that has no room beside anything at all';
    final plain = chart([
      {'is': 'bubbles', 'series': 0, 'bubbles': [bubble(5, 50, 100, 'Ana'), bubble(5, 51, 1, 'Ben'), bubble(0, 0, 25, 'Cem'), bubble(10, 100, 0, long)], 'size': 'guests'},
    ], {'series': [series('cups')]});
    final plot = drawn(plain);
    // Largest first. The one for nothing still can be found.
    expect([for (final (i, r) in numbersAt(pathsOf(plot, 'bubbles').first, 'a').indexed) if (i.isEven) r], [18, 9, 2, 2]);
    expect(toldBy(plot), ['Cem, x 0, cups 0, guests 25', 'Ana, x 5, cups 50, guests 100', 'Ben, x 5, cups 51, guests 1', '$long, x 10, cups 100, guests 0']);
    final Awake(:hits, :find) = Awake(plot);
    expect(hits[0].at.x >= 9 && hits[0].at.y + 9 <= plot.bottom + 0.1, isTrue);
    expect([find(hits[0].at.x, hits[0].at.y), find(hits[2].at.x, hits[2].at.y), find(hits[1].at.x - 15, hits[1].at.y)], [0, 2, 1]);
    expect(hits[1].row, (5, 50));
    // Ben is on Ana, whose name has the place beside both.
    expect([for (final one in plot.labels) if (one.isClear) one.words], ['Ana', 'Cem']);
    expect(toldBy(lookedAt(plain, {'names': {'guests': 'People'}})).first, 'Cem, x 0, cups 0, People 25');
    expect(toldBy(lookedAt(plain, {'up': {'scale': 'log'}})), hasLength(3));
  });

  test('a name that has no room on the right stands on the left, and else nowhere', () {
    List<Label> labels(List<Json> all) => [
      for (final one in drawn(chart([{'is': 'bubbles', 'series': 0, 'bubbles': all, 'size': 'z'}])).labels) if (one.isClear) one,
    ];
    expect(labels([bubble(0, 1, 1, 'left'), bubble(1, 1, 1, 'right')]).map((one) => '${one.words} ${one.anchor}'), ['left start', 'right end']);
    expect(labels([for (var i = 0; i < 60; i++) bubble(i, 1, 1, 'covered')]), isEmpty);
  });

  test('a hexagon has a stronger colour for more rows, and says its middle', () {
    Json hexagons(List<(num, num, int)> all, double size, int rows, int to) => {
      'is': 'hexagons', 'name': 'cups', 'hexagons': [for (final (at, value, rows) in all) {'at': at, 'value': value, 'rows': rows}],
      'wide': size, 'high': size, 'all': rows, 'ramp': {'from': 1, 'to': to, 'name': 'rows'},
    };
    final plain = chart([hexagons([(0, 0, 1), (0.5, 0.5, 10), (8, 4, 4)], 1, 15, 10)], {'series': <Json>[]});
    final plot = drawn(plain), colours = coloursOf(plot, 'hexagons');
    expect({...colours}, hasLength(3));
    expect(toldBy(plot), [
      'x 0, cups 0, Rows 1 of 15, Share of all 6.7%', 'x 0.5, cups 0.5, Rows 10 of 15, Share of all 66.7%', 'x 8, cups 4, Rows 4 of 15, Share of all 26.7%',
    ]);
    final Awake(:hits, :find) = Awake(plot);
    expect([for (final hit in hits) find(hit.at.x, hit.at.y)], [0, 1, 2]);
    // Between them there is nothing.
    expect(find((hits[1].at.x + hits[2].at.x) / 2, hits[2].at.y), null);
    // All of each is inside.
    for (final one in RegExp(r'([\d.-]+),([\d.-]+)').allMatches(pathsOf(plot, 'hexagons').join())) {
      expect(double.parse(one[1]!), inInclusiveRange(-0.1, plot.right + 0.1));
      expect(double.parse(one[2]!), inInclusiveRange(plot.top - 0.1, plot.bottom + 0.1));
    }
    // A single one is not as wide as the chart.
    final alone = drawn(chart([hexagons([(3, 3, 2)], 1e-15, 2, 2)]));
    expect(toldBy(alone).first, 'x 3, cups 3, Rows 2 of 2, Share of all 100%');
    expect(alone.hits().single.on!.size, 4);
    expect(coloursOf(lookedAt(plain, {'amounts': {'colour': 'green', 'to': 5}}), 'hexagons'), isNot(contains(colours[0])));
  });

  test('a hexagon on an axis of days is called like the nearest day', () {
    List<String> heads({required bool isDay}) => [
      for (final hit in drawn(chart([
        {
          'is': 'hexagons', 'name': 'cups', 'hexagons': [for (final day in [0.8, 2.4, 4]) {'at': day * oneDay, 'value': 1, 'rows': 1}],
          'wide': 0.8 * oneDay, 'high': 1, 'all': 3, 'ramp': {'from': 1, 'to': 2, 'name': 'rows'},
        },
      ], {'across': timeAxis(name: 'day', isDay: isDay)})).hits()) hit.tell().head,
    ];
    expect(heads(isDay: true), ['2 January 1970', '3 January 1970', '5 January 1970']);
    expect(heads(isDay: false).first, '1 January 1970, 19:12');
  });
}
