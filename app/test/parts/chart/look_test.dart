// What somebody can change about the look of a chart (D54).

import 'dart:math' as math;

import 'package:cakrawala_app/core/door.dart' show Json;
import 'package:cakrawala_app/parts/chart/figure.dart';
import 'package:cakrawala_app/parts/chart/format.dart';
import 'package:cakrawala_app/parts/chart/plot.dart';
import 'package:cakrawala_app/parts/chart/words.dart';
import 'package:flutter_test/flutter_test.dart';

import 'making.dart' hide drawn;
import 'making.dart' as making;
import 'plotted.dart';

const dayNames = ['Mon', 'Tue', 'Sat'];
Json figure(List<Json> marks, [Json more = const {}]) => chartWith(marks, {
  'about': 'minutes', 'now': [said('all', 3)], 'across': wordsAxis(dayNames, 'day'), 'series': [series('minutes')], ...more,
});
final bars = figure([{'is': 'bars', 'series': 0, 'points': [[0, 3], [1, 4], [2, 6]], 'rows': [30, 40, 60]}]);
final teaAndCoffee = [series('Tea'), series('Coffee', 'orange')];
final two = figure([
  {'is': 'bars', 'series': 0, 'points': [[0, 1], [1, 2], [2, 3]]}, {'is': 'bars', 'series': 1, 'points': [[0, 4], [1, 5], [2, 6]]},
], {'series': teaAndCoffee});
final line = figure([
  for (var i = 0; i < 2; i++) {'is': 'line', 'series': i, 'points': [[0, 1 + i], [oneDay, 10], [2 * oneDay, 100], [3 * oneDay, 1000]]},
], {'across': timeAxis(name: 'day'), 'series': teaAndCoffee});

Plot drawn(Json figure, [Json look = const {}]) => making.drawn(looked(figure, look), wide: 338, high: 162);
List<String> heads(Plot plot) => [for (final one in toldBy(plot)) one.split(',').first];
Object? leftOut(Json figure, Json look, {bool isShared = false}) => looked(figure, look, isShared: isShared)['left_out'];

/// The words of a row do not cover each other, and none ends outside.
void areApart(Plot plot, [double? at]) {
  final all = [
    for (final (:one, :wide) in [for (final one in plot.labels) if (one.y == (at ?? plot.height - 4)) (one: one, wide: one.words.length * 6.6)])
      if (switch (one.anchor) { 'end' => one.x - wide, 'middle' => one.x - wide / 2, _ => one.x } case final from) (words: one.words, from: from, to: from + wide),
  ]..sort((a, b) => a.from.compareTo(b.from));
  if (all.length < 2) fail('nothing stands below: ${plot.labels.map(labelOf)}');
  for (final (i, (:words, :from, :to)) in all.indexed) {
    if (from < -0.01 || to > plot.width + 0.01) fail('$words ends outside: $all');
    if (i > 0 && from < all[i - 1].to) fail('$words covers the one before: $all');
  }
}

/// Each step is as large as the others.
void isTens(Plot plot, List<double> all) {
  final [a, b, c, ...] = all;
  expect(b, isNot(a));
  expect(b - a - (c - b), about(0, 0.2), reason: '$all of ${labelsOf(plot)}');
}

void main() {
  test('numbers and days are written as somebody wants them', () {
    for (final (format, value, words) in const [
      ('0.0', 5.25, '5.3'), ('0', 5.25, '5'), (r'$0,0', 1234.5, r'$1,235'), (r'$0,0.00', -1234.5, r'-$1,234.50'), ('0%', 0.256, '26%'),
      ('0.0%', 0.256, '25.6%'), ('0.0 kg', 3.0, '3.0 kg'), ('0.', 3.0, '3.'), ('0', -0.2, '0'),
    ]) {
      expect(numberFormat(format)(value), words, reason: format);
    }
    final time = DateTime.utc(2026, 1, 5, 15, 7, 9).millisecondsSinceEpoch.toDouble();
    for (final (format, words) in const [
      ('%d %b', '05 Jan'), ('%-d %B %Y', '5 January 2026'), ('%a %H:%M', 'Mon 15:07'), ('%A %-I %p', 'Monday 3 PM'), ('%y-%m-%d', '26-01-05'), ('%j%%', '005%'),
    ]) {
      expect(timeFormat(format)(time), words, reason: format);
    }
  });

  test('a colour is for a group, or for one bar if there is one group', () {
    expect(coloursOf(drawn(two, {'colours': {'Coffee': '#c58af9'}})), ['seriesBlue', '#c58af9']);
    final one = drawn(bars, {'colours': {'Sat': 'orange'}});
    expect(coloursOf(one), ['seriesBlue', 'seriesOrange']);
    expect(one.hits()[2].tell().rows.first.colour, 'seriesOrange');
    expect(leftOut(bars, {'colours': {'Sta': 'red'}}), ['nothing here is called “Sta”, only “Mon”, “Tue” and “Sat”']);
    expect(leftOut(bars, {'colours': {'Sta': 'red'}}, isShared: true), isEmpty);
  });

  test('the order says which groups there are, and everything goes with them', () {
    expect(toldBy(drawn(bars, {'order': ['Sat', 'Mon']})), ['Sat, minutes 6, Rows 60', 'Mon, minutes 3, Rows 30']);
    final less = looked(bars, {'order': ['Sat', 'Mon']});
    expect([less['now'], less['left_out']], [<Json>[], ['only some are shown']]);
    final all = looked(bars, {'order': ['Sat', 'Mon', 'Tue']});
    expect(all['now'], hasLength(1));
    expect(all['left_out'], isEmpty);
    expect(toldBy(drawn(two, {'order': ['Coffee', 'Tea']})).first, 'Mon, Coffee 4, Tea 1');
    expect(toldBy(drawn(two, {'order': ['Coffee']})).first, 'Mon, Coffee 4');
    expect(toldBy(drawn(bars, {'across': {'from': 'Tue'}})), hasLength(2));
  });

  test('other names are in the legend, below the chart and in the box', () {
    final plot = drawn(two, {'names': {'Tea': 'Any tea', 'Mon': 'Monday'}, 'colours': {'Tea': 'teal'}});
    expect(toldBy(plot).first, 'Monday, Any tea 1, Coffee 4');
    expect(coloursOf(plot).first, 'seriesTeal');
  });

  test('other names are in the last line too, and for a column with what is taken of it', () {
    final got = looked({
      ...bars, 'up': {...aNumber, 'name': 'average minutes'},
      'now': [said('false', 3), said('median minutes', 'false'), said('low to high', {'from': 1, 'to': 2}), said('minutes to go', 4)],
    }, {'names': {'false': 'kept', 'minutes': 'waiting time', 'low': 'lowest', 'high': 'highest'}});
    expect(got['now'], [said('kept', 3), said('median waiting time', 'kept'), said('lowest to highest', {'from': 1, 'to': 2}), said('minutes to go', 4)]);
    expect(Chart(got).up.name, 'average waiting time');
    expect(got['left_out'], isEmpty);
  });

  test('other names leave groups alone that only sound like a column', () {
    final places = {...bars, 'across': wordsAxis(['largest city', 'low to high', 'city'], 'place'), 'series': [series('average city')]};
    final plot = drawn(places, {'names': {'city': 'Town', 'low': 'lowest', 'high': 'highest'}});
    expect(heads(plot), ['largest city', 'low to high', 'Town']);
    expect(toldBy(plot).first, contains('average Town 3'));
    final groups = {...two, 'series': [series('largest city'), series('city', 'orange')], 'now': [said('largest city', 3)]};
    expect(toldBy(drawn(groups, {'names': {'city': 'Town'}})).first, 'Mon, largest city 1, Town 4');
  });

  test('what stands below a chart is inside of it and apart', () {
    areApart(drawn(figure([{'is': 'dots', 'series': 0, 'points': [[0, 1], [5, 1], [7, 2], [9, 3]]}], {'across': aNumber}), {'across': {'scale': 'log'}}));
    for (var many = 24; many <= 200; many++) {
      areApart(drawn(figure([
        {'is': 'bars', 'series': 0, 'points': [for (var i = 0; i < many; i++) [i, i]]},
      ], {'across': wordsAxis([for (var i = 0; i < many; i++) '${1950 + i}'], 'year')})));
    }
    for (var many = 2; many <= 30; many++) {
      final columns = [for (var i = 0; i < many; i++) 'Something long$i'];
      final cells = [
        for (var up = 0; up < 2; up++)
          for (final (across, column) in columns.indexed)
            {'across': across, 'up': up, 'tone': 'main', 'strength': 0.5, 'words': [1], 'name': '${'ab'[up]}, $column', 'said': <Json>[]},
      ];
      final chart = looked(figure([{'is': 'cells', 'cells': cells}], {'across': wordsAxis(columns), 'up': wordsAxis(['a', 'b'])}), const {});
      for (final wide in const [180.0, 250.0, 338.0, 600.0]) {
        final plot = making.drawn(chart, wide: wide, high: 162), y = plot.labels.map((one) => one.y).reduce(math.max);
        if (plot.labels.where((one) => one.y == y).length > 1) areApart(plot, y);
      }
    }
  });

  test('of many numbers below a chart, every second one or fewer stand there', () {
    final hours = [for (var hour = 0; hour < 24; hour++) '$hour'];
    Json day(List<String> names) => figure([{'is': 'bars', 'series': 0, 'points': [for (var i = 0; i < 24; i++) [i, i]]}], {'across': wordsAxis(names, 'hour')});
    final shown = [for (final words in labelsOf(drawn(day(hours)))) if (hours.contains(words)) words];
    expect(shown.sublist(shown.length - 8), ['0', '3', '6', '9', '12', '15', '18', '21']);
    // Of names, only the ends do, because nobody could guess what is between them.
    final names = [for (final hour in hours) 'Building $hour'];
    expect(labelsOf(drawn(day(names))).where((words) => words.startsWith('Buil')), hasLength(2));
  });

  test('the scale ends where somebody wants it, and nothing is drawn outside', () {
    final plot = drawn(bars, {'up': {'to': 8, 'name': 'minutes'}});
    expect(labelsOf(plot).take(4), ['0', '4', '8', 'minutes']);
    expect(plot.top, plot.lines.last);
    final low = drawn(bars, {'up': {'to': 5}});
    expect(low.window!.y, greaterThanOrEqualTo(low.top - 1));
    expect(labelsOf(drawn(bars, {'up': {'ticks': [0, 3, 6]}})).take(3), ['0', '3', '6']);
    final days = drawn(line, {'across': {'from': '1970-01-02', 'to': '1970-01-03', 'format': '%d.%m.'}});
    expect(toldBy(days), hasLength(2));
    expect(labelsOf(days).sublist(days.labels.length - 2), ['02.01.', '03.01.']);
    expect(whyNot(looked(line, {'across': {'from': '1999-01-01'}})), 'There is nothing between these two ends.');
  });

  test('on a scale of tens, each step is as large as the others', () {
    const Json tens = {'up': {'scale': 'log'}};
    final plot = drawn(line, tens);
    expect(labelsOf(plot).take(4), ['1', '10', '100', '1,000']);
    isTens(plot, plot.lines);
    final withZero = figure([{'is': 'bars', 'series': 0, 'points': [[0, 0], [1, 5], [2, 50]]}]);
    expect(leftOut(withZero, tens), ['1 value not above 0 left out']);
    expect(drawn(withZero, tens).lines, hasLength(3));
    for (final (to, ticks) in const [(100, ['0', '50', '100']), (0.3, ['0', '0.1', '0.2', '0.3']), (7, ['0', '2', '4', '6'])]) {
      expect(labelsOf(drawn(bars, {'up': {'to': to}})).take(ticks.length), ticks);
    }
    // One step alone has a few between.
    expect(labelsOf(drawn(bars, tens)).take(4), ['1', '2', '5', '10']);
  });

  test('a percentage on an axis is written as one, whatever its format is', () {
    final shares = {...two, 'bars': 'shares'};
    expect(labelsOf(drawn(shares, {'up': {'format': '0%'}})).take(3), ['0%', '50%', '100%']);
    expect(labelsOf(drawn(shares, {'up': {'format': '0.0'}})).take(3), ['0.0', '50.0', '100.0']);
    Json percents(String percent, List<Json> marks, [Json more = const {}]) => figure(marks, {'percent': percent, 'across': aNumber, ...more});
    Json curve(String percent) => percents(percent, [{'is': 'line', 'series': 0, 'points': [[0, 0], [40, 60], [100, 100]]}]);
    final both = drawn(curve('both'), {'up': {'format': '0%'}, 'across': {'format': '0%'}});
    expect(labelsOf(both).take(3), ['0%', '50%', '100%']);
    expect(labelsOf(both).skip(3).every((words) => RegExp(r'^(\d\d?|100)%$').hasMatch(words)), isTrue, reason: '${labelsOf(both)}');
    expect(toldBy(both)[1], '40%, minutes 60%');
    expect(toldBy(drawn(curve('up'), {'format': '0.0%'}))[1], '40, minutes 60.0%');
    // What else a point has is no percentage.
    final hits = percents('both', [
      {'is': 'line', 'series': 0, 'points': [[10, 50], [90, 100]], 'said': [for (final value in [0.8, 0.4]) [said('Score from', value)]]},
    ], {'series': [series('Tea')]});
    expect(toldBy(drawn(hits, {'format': '0%'})).map((one) => one.split(', ').last), ['Score from 80%', 'Score from 40%']);
    final corner = percents('up', [
      {'is': 'line', 'series': 0, 'points': [[0, 0], [9, 100]]}, {'is': 'corner', 'series': 0, 'at': 4, 'up': 90, 'name': '9 of 10 within'},
    ]);
    expect(labelsOf(drawn(corner, {'up': {'format': '0%'}})), contains('9 of 10 within 4'));
    expect(labelsOf(drawn(corner, {'up': {'format': '0%'}, 'across': {'format': '0.0 min'}})), contains('9 of 10 within 4.0 min'));
    final split = percents('up', [
      {'is': 'line', 'series': 0, 'points': [[0, 20], [1, 50]]}, {'is': 'line', 'series': 1, 'points': [[0, 10], [1, 30]]},
    ], {'is_split': true, 'series': teaAndCoffee});
    expect(drawn(split, {'up': {'format': '0%'}}).says, startsWith('each from 0% to 60%'));
  });

  test('each point asks for its own row, also if some before it are left out', () {
    final strip = figure([{'is': 'dots', 'series': 0, 'points': [[0, 0], [0.1, 5], [1, 7], [2, 9]], 'names': ['a', 'b', 'c', 'd']}]);
    final plot = drawn(strip, {'order': ['Tue', 'Mon'], 'up': {'scale': 'log'}});
    expect([for (final hit in plot.hits()) (hit.tell().head, hit.row)], [('c', (1.0, 7.0)), ('b', (0.1, 5.0))]);
  });

  test('a scale of tens stays one, also with a point at 0 or an end that it never comes to', () {
    final points = [[0, 5], [1, 5], [10, 6], [100, 7]];
    final across = figure([
      {'is': 'area', 'series': 0, 'points': [for (final [at, value] in points) [at, value - 1, value + 1]], 'is_guide': true},
      {'is': 'line', 'series': 0, 'points': points, 'rows': [0, 1, 2, 3]},
    ], {'across': aNumber});
    for (final Json look in const [{'scale': 'log'}, {'scale': 'log', 'from': 0}, {'scale': 'log', 'from': -5}]) {
      final plot = drawn(across, {'across': look});
      expect(heads(plot), ['1', '10', '100']);
      expect(toldBy(plot).first, '1, minutes 5, Rows 1');
      isTens(plot, [for (final hit in plot.hits()) hit.at.x]);
      expect(leftOut(across, {'across': look}), ['1 value not above 0 left out']);
    }
    for (final from in [0, -5]) {
      final plot = drawn(line, {'up': {'scale': 'log', 'from': from}});
      expect(labelsOf(plot).take(4), ['1', '10', '100', '1,000']);
      isTens(plot, plot.lines);
    }
    expect(labelsOf(drawn(line, {'up': {'scale': 'log', 'to': 0}})).take(4), ['1', '10', '100', '1,000']);
    // The first bar goes down to 0, where the scale never comes to, so it begins with the chart.
    final many = figure([
      {'is': 'bins', 'series': 0, 'bins': [for (final (from, to) in const [(-1, 0), (0, 1), (1, 10), (10, 100), (100, 1000)]) {'from': from, 'to': to, 'value': 3, 'said': <Json>[]}]},
    ], {'across': aNumber});
    final plot = drawn(many, {'across': {'scale': 'log'}});
    isTens(plot, [for (final hit in plot.hits()) hit.at.x]);
    expect(heads(plot), ['0 to 1', '1 to 10', '10 to 100', '100 to 1000']);
    expect(leftOut(many, {'across': {'scale': 'log'}}), ['1 bar not above 0 left out']);
  });

  test('small numbers from left to right read as those that go up', () {
    Plot dots(List<List<num>> points) => drawn(figure([{'is': 'dots', 'series': 0, 'points': points}], {'across': aNumber}));
    Plot cloud(double size) => dots([for (final [at, value] in const <List<num>>[[0, 0], [1, 1], [2, 2.3], [3, 3]]) [at * size, value * size]]);
    expect(labelsOf(cloud(1e-8)), ['0', '1.0e-8', '2.0e-8', '3.0e-8', '0', '1.0e-8', '2.0e-8', '3.0e-8']);
    expect(toldBy(cloud(1e-8))[2], '2.00e-8, minutes 2.30e-8');
    final below = labelsOf(cloud(2.5e-7)).skip(4);
    expect({...below}, hasLength(below.length));
    expect(labelsOf(cloud(0.1)).skip(4), ['0', '0.1', '0.2', '0.3']);
    expect(labelsOf(dots([[2020, 1], [2026, 2]])), contains('2024'));
    final part = figure([{'is': 'line', 'series': 0, 'points': [[0, 0], [0.5, 60]]}], {'percent': 'both', 'across': aNumber});
    expect(labelsOf(drawn(part)), contains('0.2%'));
    expect(placeWords(1.234e-5), '0.0000123');
  });

  test('lines, areas and notes stand where they were put', () {
    final plot = drawn(bars, {
      'lines': [{'at': 5, 'name': 'goal', 'colour': 'yellow'}, {'across': 'Sat'}],
      'areas': [{'from': 1, 'to': 2, 'name': 'calm'}, {'across': ['Mon', 'Tue'], 'colour': 'teal'}],
      'notes': [{'across': 'Sat', 'up': 6, 'text': 'rain'}],
    });
    expect(kindsOf(plot), ['zone', 'zone', 'bars', 'rule', 'rule']);
    expect(coloursOf(plot).sublist(1, 4), ['seriesTeal', 'seriesBlue', 'note']);
    expect(labelsOf(plot), containsAll(['goal', 'calm', 'rain']));
    expect(leftOut(bars, {'lines': [{'across': 'Fri'}]}), ['nothing here is called “Fri”, only “Mon”, “Tue” and “Sat”']);
  });

  test('the value stands on each bar, in a colour that can be read', () {
    final plot = drawn(bars, {'values': true, 'format': '0.0', 'colours': {'Sat': '#ffffff'}});
    final on = [for (final one in plot.labels) if (one.ink != null) one];
    expect(on.map((one) => one.words), ['3.0', '4.0', '6.0']);
    expect(on[2].ink, night.inkOn('#ffffff'));
    expect(night.inkOn('#000000'), isNot(night.inkOn('#ffffff')));
    // A flat one has it above.
    final flat = drawn(figure([{'is': 'bars', 'series': 0, 'points': [[0, 0.1], [1, 60]]}]), {'values': true});
    expect([for (final one in flat.labels) if (one.words == '0.1') one.isClear], [true]);
  });

  test('lines have their dashes, marks and thickness', () {
    final plot = drawn(line, {'thick': 3, 'dashes': ['Coffee'], 'marks': {'Tea': 'square', 'Coffee': 'ring'}, 'opacity': 0.5, 'grid': false});
    expect(kindsOf(plot), ['line', 'signs', 'dashes', 'hollow']);
    expect([for (final shape in drawnOf(plot)) if (shape.kind == 'line' || shape.kind == 'dashes') shape.thick], [3, 3]);
    expect((plot.lines.length, plot.opacity), (0, 0.5));
    expect(Chart(looked(bars, {'height': 240})).finish.height, 240);
    expect(drawn(bars, {'height': 240}).height, 240);
  });

  test('amounts have other colours, on one side or on both sides of a middle', () {
    String fill(Json amounts, double value) => night.amountIn(-10, 10, Amounts(amounts), value).fill;
    const Json middle = {'middle': 0};
    expect(fill({'colour': 'teal'}, 2), '#1f9e8f');
    expect(fill(middle, 5), isNot(fill(middle, -5)));
    expect((fill(middle, 6), fill(middle, -6)), ('#3987e5', '#e8794c'));
    final map = figure([
      {
        'is': 'cells', 'ramp': {'from': 0, 'to': 4, 'name': 'cups'},
        'cells': [
          for (final (across, day) in dayNames.indexed)
            {'across': across, 'up': 0, 'tone': 'main', 'strength': across / 2, 'words': <Object>[], 'name': 'Tea, $day', 'said': [said('cups', across * 2)]},
        ],
      },
    ], {'up': wordsAxis(['Tea']), 'series': <Json>[]});
    final plot = drawn(map, {'amounts': {'colour': 'teal', 'to': 8}, 'values': true, 'format': '0.0', 'names': {'Tea': 'Any tea', 'Sat': 'Saturday'}});
    expect([for (final cell in cellsOf(plot)) cell.words], [['0.0'], ['2.0'], ['4.0']]);
    expect(toldBy(plot)[2], 'Any tea, Saturday, cups 4.0');
    final Json first = Chart(looked(map, {'amounts': {'to': 8}})).marks.first.json;
    expect((first['ramp'] as Json)['to'], 8);
    expect(((first['cells'] as List)[2] as Json)['amount'], 4);
  });
}
