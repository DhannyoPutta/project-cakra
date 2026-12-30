// The marks of the thirteen charts that came later: places over time, parts of a series, groups that
// fit or not, reasons of a model, sounds and hills.

import 'dart:math' as math;

import 'package:cakrawala_app/core/door.dart' show Json;
import 'package:cakrawala_app/look/mixing.dart';
import 'package:cakrawala_app/parts/chart/closer.dart';
import 'package:cakrawala_app/parts/chart/figure.dart';
import 'package:cakrawala_app/parts/chart/legend.dart';
import 'package:cakrawala_app/parts/chart/plot.dart';
import 'package:cakrawala_app/parts/chart/swarms.dart';
import 'package:flutter_test/flutter_test.dart';

import 'making.dart' hide drawn;
import 'making.dart' as making;
import 'plotted.dart';

Json made(List<Json> marks, [Json more = const {}]) => chartWith(marks, {'series': [series('One')], ...more});
Plot drawn(Json chart, [double wide = 330]) => making.drawn(chart, wide: wide, high: 162);
Plot lookedAt(Json chart, Json look) => drawn(looked(chart, look));

/// The places of one thing over time, and nothing where it is missing.
Json line(int up, List<int?> places) => {
  'up': up, 'points': [for (final (at, place) in places.indexed) if (place != null) [at, place]],
  'said': [for (final place in places) if (place != null) [said('Place', '$place of 3')]],
};
final ranked = made([
  for (final (i, places) in const [[3, 2, 1], [1, 1, 3], [2, null, 2]].indexed) {'is': 'ranks', 'series': i, 'ranks': [line(i, places)]},
], {
  'across': wordsAxis(['Jan', 'Feb', 'Mar']), 'up': wordsAxis(['Iced', 'Tea', 'A drink with a name that is far too long for a small card']),
  'series': [series('Climbed most'), series('Fell most', 'orange'), series('The rest', 'grey')],
});

/// Four rows: what was measured, two parts of it, and bars for what is left.
final below = made([
  {'is': 'line', 'series': 0, 'points': [[0, 100], [1, 120], [2, 110], [3, 160]]},
  {'is': 'line', 'series': 1, 'points': [[0, null], [1, 115], [2, 125], [3, null]]},
  {'is': 'line', 'series': 2, 'points': [[0, -5], [1, 5], [2, -5], [3, 5]]},
  {'is': 'bars', 'series': 3, 'points': [[1, 0.5]]},
  {'is': 'bars', 'series': 4, 'points': [[2, -10.4]]},
], {'is_below': true, 'series': [for (final name in ['cups', 'Trend', 'Each week again', 'What is left', 'Unusual']) series(name)]});

const longName = 'A group with a name that is far too long for a small card';
Json fit(int series, int rows, List<num> values) =>
    {'is': 'fit', 'series': series, 'rows': rows, 'average': values.first, 'values': values, 'said': [said('Rows', {'rows': rows})]};
final fitting = made([fit(0, 90, [0.9, 0.8, 0.5]), fit(1, 9, [0.3, -0.25]), {'is': 'rule', 'is_upright': true, 'at': 0.6, 'name': 'Average'}], {
  'series': [series('Every day'), series(longName, 'orange')],
});

const longThing = 'A thing with a name that is far too long for a small card';
final reasons = made([
  {
    'is': 'swarms', 'adds': 'adds', 'value': 'was',
    'swarms': [
      {'up': 0, 'points': [for (var i = 0; i < 8; i++) {'adds': 5 + i % 4 / 100, 'value': i, 'strength': i / 7}]},
      {'up': 1, 'points': [{'adds': -3, 'value': null, 'strength': null}, {'adds': 0, 'value': 1, 'strength': 1}]},
    ],
  },
], {'up': wordsAxis(['heat', longThing])});

/// Three times and three pitches: 0, 10 and 20. The middle one is the loudest, and then the highest.
const Json field = {
  'is': 'field', 'from': 0, 'wide': 1, 'columns': 3, 'low': -5, 'high': 10, 'rows': 3, 'quieter': [20, 0, 20, 20, 3, 7, 20, 9, 5], 'quietest': 20, 'unit': 'hertz',
};
final sound = made([field], {'across': {...aNumber, 'name': 'second'}, 'up': {...aNumber, 'from': 0, 'to': 20}});

/// Three by three places with one hill in the middle.
final hill = made([
  {
    'is': 'hills', 'across': [0, 1, 2], 'up': [10, 20, 30], 'values': [0, 0, null, 0, 4, 0, 0, 0, 0], 'top': 4,
    'ground': [[[0, 10], [1, 10], [1, 20], [2, 20], [2, 30], [0, 30]]],
    'hills': [{'level': 2, 'edges': [[[0.5, 20], [1, 15], [1.5, 20], [1, 25]]], 'lines': [[[0.5, 20], [1, 15], [1.5, 20], [1, 25], [0.5, 20]]]}],
    'ramp': {'from': 2, 'to': 2, 'name': 'points'},
  },
], {'across': {...aNumber, 'name': 'heat'}, 'up': {...aNumber, 'name': 'seconds'}});

void main() {
  test('a point can say more than its two numbers, also where some of them have no place', () {
    final points = made([
      {'is': 'dots', 'series': 0, 'points': [[-1, 2], [3, 4]], 'said': [[said('cups', 2)], [said('cups', 4), said('Rows', {'rows': 1})]]},
    ]);
    expect(toldBy(drawn(points)), ['One, cups 2', 'One, cups 4, Rows 1']);
    expect(toldBy(lookedAt(points, {'across': {'scale': 'log'}})), ['One, cups 4, Rows 1']);
  });

  test('the lines of a bump chart end beside their names, and are cut where a group is missing', () {
    final plot = drawn(ranked);
    // The one that climbed is drawn last, so it lies on top.
    expect(coloursOf(plot, 'line').last, 'seriesBlue');
    expect(pathsOf(plot, 'line').map((path) => (countOf(path, 'M'), countOf(path, 'C'))), [(2, 0), (1, 2), (1, 2)]);
    Label label(String words) => plot.labels.firstWhere((one) => one.words.startsWith(words));
    expect((label('Iced').y, label('Tea').y), (label('1').y, label('3').y));
    expect(label('A drink').words.endsWith('…') && label('Iced').isClear && !label('A drink').isClear, isTrue);
    expect(plot.labels.every((one) => one.x >= 0 && one.x <= 330), isTrue);
    expect(toldBy(plot).first, 'Iced, Jan, Place 3 of 3');
    expect(toldBy(plot), hasLength(8));
  });

  test('a group of a bump chart can have its own name and colour, and others can be left out', () {
    final own = lookedAt(ranked, {'colours': {'Tea': 'teal'}, 'names': {'Tea': 'Green tea'}, 'order': ['Tea', 'Iced'], 'across': {'from': 'Feb'}});
    expect(toldBy(own), ['Green tea, Feb, Place 1 of 3', 'Green tea, Mar, Place 3 of 3', 'Iced, Feb, Place 2 of 3', 'Iced, Mar, Place 1 of 3']);
    expect(coloursOf(own, 'line'), contains('seriesTeal'));
    // Without a name on its axis, the days have none in the box.
    final one = made([
      {'is': 'ranks', 'series': 0, 'ranks': [{'up': 0, 'points': [[0, 1], [oneDay, 1]], 'said': [<Json>[], <Json>[]]}]},
    ], {'across': timeAxis(), 'up': wordsAxis(['Iced'])});
    expect(toldBy(drawn(one)), ['Iced, 1 January 1970', 'Iced, 2 January 1970']);
  });

  test('the parts of a line stand below each other, all at the same scale', () {
    final plot = drawn(below), lines = [for (final shape in drawnOf(plot, 'line')) if (!shape.colour.contains('grid')) shape.path];
    double highOf(String path) {
      final all = [for (final one in RegExp(r'[-\d.]+,([-\d.]+)').allMatches(path)) double.parse(one[1]!)];
      return all.reduce(math.max) - all.reduce(math.min);
    }
    // The first one goes 60 up and down, the trend 10 and the week 10.
    expect(lines, hasLength(5));
    expect(highOf(lines[0]) / highOf(lines[1]), about(6, 0.1));
    expect(highOf(lines[1]), about(highOf(lines[2]), 0.2));
    final names = [for (final name in ['cups', 'Trend', 'Each week again', 'What is left']) plot.labels.firstWhere((one) => one.words == name).y];
    expect(names, [...names]..sort());
    expect(labelsOf(plot), contains('2, -10'));
    expect(hasLegend(Chart(below)), isFalse);
    expect(toldBy(plot)[2], '2, cups 110, Trend 125, Each week again -5, Unusual -10.4');
    // Where the trend has not begun, nothing is said about it.
    expect(toldBy(plot)[0], '0, cups 100, Each week again -5');
  });

  test('a part of the rows can be looked at, and very large, equal or missing numbers break nothing', () {
    final part = lookedAt(below, {'across': {'from': 1, 'to': 2}, 'format': '0.0'});
    expect(toldBy(part).map((one) => one.split(',')[1]), [' cups 120.0', ' cups 110.0']);
    expect(whyNot({...below, 'marks': <Json>[]}), isNot('it can be drawn'));
    for (final values in const <List<num>>[[5], [5, 5, 5], [-1.7e308, 1.7e308], [1e-320, 0]]) {
      drawn({...below, 'marks': [for (var i = 0; i < 2; i++) {'is': 'line', 'series': i, 'points': [for (final (at, value) in values.indexed) [at, value]]}]}, 90);
    }
  });

  test('each row of a group has a thin bar, and what does not fit goes to the left of 0', () {
    final plot = drawn(fitting);
    final [many, few] = pathsOf(plot, 'bars');
    expect(hasLegend(Chart(fitting)), isFalse);
    final zero = numbersAt(pathsOf(plot, 'line')[1], 'M').first, ends = numbersAt(few, 'H');
    expect(ends[0] > zero && ends[1] < zero && ends[2] == zero, isTrue);
    expect(countOf(many, 'H'), 4);
    expect(labelsOf(plot), containsAll(['Average 0.60', '90 rows']));
    expect(plot.labels.every((one) => one.x >= 0 && one.x <= 330), isTrue);
    expect(toldBy(plot).sublist(2, 4), ['Every day, This row 0.5, Rows 90', '$longName, This row 0.3, Rows 9']);
  });

  test('a group that fits can have another name and colour, and can stand alone', () {
    final own = lookedAt(fitting, {'order': ['Every day'], 'colours': {'Every day': 'teal'}});
    expect(toldBy(own), hasLength(3));
    expect(coloursOf(own, 'bars'), contains('seriesTeal'));
    drawn(made([fit(0, 1, [0])]), 90);
    // Next to each other, both would read as one number.
    List<String> below(double wide) => [for (final words in labelsOf(drawn(fitting, wide))) if (words == '0.5' || words.contains('fits well')) words];
    expect([below(600), below(200)], [['0.5', '1 fits well'], ['1 fits well']]);
  });

  test('points that would lie on each other stand beside each other, in their own row', () {
    final plot = drawn(reasons), spots = [for (final hit in plot.hits()) hit.at], row = spots.take(8).toList();
    // The radius goes from 1.4 to 2.8, and two of them can cover each other a little.
    final gaps = [
      for (final (i, one) in row.indexed) for (final other in row.take(i)) math.sqrt(math.pow(one.x - other.x, 2) + math.pow(one.y - other.y, 2)),
    ];
    expect(gaps.reduce(math.min), greaterThan(2 * halfOf(0) * 0.88));
    expect(row.map((one) => one.y).reduce(math.max), lessThan(spots.skip(8).map((one) => one.y).reduce(math.min)));
    expect([for (final hit in drawn(reasons).hits()) hit.at], spots);
    expect(labelsOf(plot), containsAll(['+4', '0']));
    expect(toldBy(plot).sublist(8), ['$longThing, adds -3, was none', '$longThing, adds 0, was 1']);
  });

  test('a low value is small and orange, and a high one large and blue', () {
    expect(halfOf(0) < halfOf(null) && halfOf(null) < halfOf(1), isTrue);
    final low = readColour(swarmPaint(night, 0)), high = readColour(swarmPaint(night, 1));
    expect(low.r > low.b && high.b > high.r, isTrue);
    expect(swarmPaint(night, null), swarmPaint(night, 0.5));
    final own = lookedAt(reasons, {'names': {'heat': 'Heat', 'adds': 'cups'}, 'order': ['heat'], 'format': '0.0'});
    expect(toldBy(own).first, 'Heat, cups +5.0, was 0');
    drawn(made([
      {'is': 'swarms', 'adds': 'a', 'value': 'b', 'swarms': [{'up': 0, 'points': [{'adds': 0, 'value': 1, 'strength': 0.5}]}]},
    ], {'up': wordsAxis(['x'])}), 90);
  });

  test('a spectrogram has the low pitches at the bottom, and a stronger colour where it is louder', () {
    final plot = drawn(sound);
    final FieldShape(:fills, :up) = plot.shapes.first as FieldShape;
    expect(fills, hasLength(9));
    expect((fills[0], fills[1]), (night.amountOf('main', 0).fill, night.amountOf('main', 1).fill));
    for (var i = 1; i < up.length; i++) {
      expect(up[i], lessThan(up[i - 1]));
    }
    expect((up[0], up[3]), (plot.bottom, plot.top));
    // The arrow keys go along the loudest ones first.
    expect(toldBy(plot).take(4), [
      'second 0.5, Pitch 10 hertz, Quieter by 0 dB', 'second 1.5, Pitch 10 hertz, Quieter by 3 dB',
      'second 2.5, Pitch 20 hertz, Quieter by 5 dB', 'second 0.5, Pitch 0 hertz, Quieter by at least 20 dB',
    ]);
    expect(toldAt(plot, 1, plot.bottom - 1), contains('Pitch 0 hertz'));
    expect(toldAt(plot, plot.right + 5, 50), null);
  });

  test('each time of a short sound has a name of its own', () {
    final short = made([{...field, 'wide': 160}], {'across': timeAxis(isDay: false), 'up': {...aNumber, 'from': 0, 'to': 20}});
    final heads = [for (final one in toldBy(drawn(short)).take(3)) one.split(', Pitch').first];
    expect(heads, ['1 January 1970, 00:00:00.08', '1 January 1970, 00:00:00.24', '1 January 1970, 00:00:00.4']);
  });

  test('a part of a spectrogram can be looked at more closely', () {
    final plot = drawn(sound), part = plot.partOf!(plot.right / 2, plot.right)!;
    expect(part.from, 1.5);
    final near = drawn(closerTo(Chart(sound), part).json);
    expect(toldBy(near).take(2).map((one) => one.substring(0, 10)), ['second 1.5', 'second 2.5']);
    expect(plot.partOf!(0, plot.right), null);
    expect(toldBy(lookedAt(sound, {'across': {'from': 2}})), hasLength(3));
  });

  test('a map has a stronger colour for higher ground, a dot on top and its number', () {
    final plot = drawn(hill);
    final [ground, higher, ...] = coloursOf(plot, 'bars');
    expect(ground, isNot(higher));
    expect(plot.labels.any((one) => one.words == '4' && one.ink != null), isTrue);
    expect(toldBy(plot).take(3), ['heat 0, seconds 10, points 0', 'heat 1, seconds 10, points 0', 'heat 0, seconds 20, points 0']);
    expect(toldBy(plot), hasLength(8));
    expect(plot.hits()[3].at.x, plot.right / 2);
  });

  test('the numbers of the lines on a map stand on one colour, where they can be read', () {
    // Rings around one place, from calm ground to the strongest colour.
    final rings = [
      for (var level = 1; level <= 5; level++)
        if ((3 - level / 2, 30 - level * 5) case (final x, final y))
          {'level': level, 'ring': [[3 - x, 30], [3, 30 - y], [3 + x, 30], [3, 30 + y], [3 - x, 30]]},
    ];
    final map = made([
      {
        'is': 'hills', 'across': [0, 3, 6], 'up': [0, 30, 60], 'values': [0, 0, 0, 0, 6, 0, 0, 0, 0], 'top': 4, 'ground': [[[0, 0], [6, 0], [6, 60], [0, 60]]],
        'hills': [for (final one in rings) {'level': one['level'], 'edges': [one['ring']], 'lines': [one['ring']]}],
        'ramp': {'from': 1, 'to': 5, 'name': 'points'},
      },
    ]);
    for (final (side, paper) in [('dark', night), ('light', day)]) {
      for (final colour in [null, 'teal', 'grey', '#ffff00', '#101010']) {
        final chart = colour == null ? map : looked(map, {'amounts': {'colour': colour}});
        final plot = plotOf(Chart(chart), paper, colour == null ? 900 : 330, 162) as Plot;
        final fills = coloursOf(plot, 'bars'), numbers = [for (final one in plot.labels) if (one.ink != null && one.words != '6') one];
        expect(numbers.length, greaterThanOrEqualTo(2), reason: '$side, $colour');
        // First the ground, then what is over each line, and then what is below each number.
        expect(fills, hasLength(1 + 5 + numbers.length));
        for (final (i, Label(:words, :ink)) in numbers.indexed) {
          final under = fills[6 + i];
          expect(under, fills[int.parse(words)], reason: '$side, $colour: $words');
          expect(contrast(readColour(ink!), readColour(under)), greaterThanOrEqualTo(4.5), reason: '$side, $colour: $words');
        }
      }
    }
  });

  test('a map can have other names, ends and colours', () {
    final own = lookedAt(hill, {
      'names': {'heat': 'Heat', 'points': 'Taste'}, 'across': {'from': 1}, 'up': {'from': 20, 'name': 'Time'}, 'amounts': {'colour': 'teal'}, 'format': '0.0',
    });
    expect(toldBy(own), ['Heat 1, Time 20, Taste 4.0', 'Heat 2, Time 20, Taste 0.0', 'Heat 1, Time 30, Taste 0.0', 'Heat 2, Time 30, Taste 0.0']);
    expect(coloursOf(own, 'bars')[1], isNot(coloursOf(drawn(hill), 'bars')[1]));
    drawn(hill, 90);
  });
}
