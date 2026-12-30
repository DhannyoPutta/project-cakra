// The charts about how sure something is, and the one about where things go.

import 'package:cakrawala_app/core/door.dart' show Json;
import 'package:cakrawala_app/parts/chart/closer.dart';
import 'package:cakrawala_app/parts/chart/figure.dart';
import 'package:cakrawala_app/parts/chart/plot.dart';
import 'package:cakrawala_app/parts/chart/pointer.dart';
import 'package:flutter_test/flutter_test.dart';

import 'making.dart' hide drawn;
import 'making.dart' as making;

Plot drawn(Json chart, [double wide = 300]) => making.drawn(chart, wide: wide, high: 160);

/// Only what is between these two places.
Plot closer(Json chart, double from, double to) => drawn(closerTo(Chart(chart), drawn(chart).partOf!(from, to)!).json);

Json range(int at, num low, num middle, num high) =>
    {'at': at, 'low': low, 'from': middle, 'middle': middle, 'to': middle, 'high': high, 'far': <num>[], 'said': [said('Average', middle)]};
final averages = chartWith([
  {'is': 'boxes', 'series': 0, 'style': 'range', 'boxes': [range(0, 10, 12, 14), range(1, 20, 25, 30), range(2, 18, 18, 18)]},
], {'across': wordsAxis(['Mon', 'Tue', 'Sun'])});

Json estimates(List<(num from, num value, num to)> all, {bool isRatio = false, int? overall}) => {
  'is': 'estimates', 'series': 0, 'is_ratio': isRatio,
  'estimates': [
    for (final (up, (from, value, to)) in all.indexed) {'up': up, 'from': from, 'value': value, 'to': to, 'is_overall': up == overall, 'said': [said('percent', value)]},
  ],
};
final shops = chartWith([estimates([(3, 8, 16), (-11, -3, 5), (3, 6, 9)], overall: 2)], {
  'across': {...aNumber, 'name': 'percent'}, 'up': wordsAxis(['Harbour', 'Station', 'Overall']),
});

final stays = chartWith([
  {
    'is': 'line', 'series': 0, 'is_steps': true, 'is_falling': true, 'rows': [4, 4, 2, 1], 'points': [[0, 100], [1, 75], [3, 37.5], [4, 0]],
    'said': [for (final percent in [100, 75, 37.5, 0]) [said('Share', {'percent': percent})]],
  },
  {'is': 'area', 'series': 0, 'is_steps': true, 'is_guide': true, 'points': [[0, 100, 100], [1, 30, 100], [3, 0, 90], [4, null, null]]},
], {'across': {...aNumber, 'name': 'months'}, 'up': {...aNumber, 'from': 0, 'to': 100}, 'percent': 'up', 'series': [series('Share')]});

Json place(int up, int stage, num value, [String colour = 'blue']) => {'up': up, 'stage': stage, 'value': value, 'colour': colour, 'said': [said('visitors', value)]};
Json stream(int from, int to, num value) =>
    {'from': from, 'to': to, 'value': value, 'said': [said('visitors', {'count': value, 'all': 100, 'of': 'Walked by', 'is_amount': true})]};
final visits = chartWith([
  {
    'is': 'streams', 'series': 0, 'places': [place(0, 0, 100), place(1, 0, 60, 'orange'), place(2, 1, 90), place(3, 1, 70, 'grey')],
    'streams': [stream(0, 2, 60), stream(0, 3, 40), stream(1, 2, 30), stream(1, 3, 30)],
  },
], {'up': wordsAxis(['Walked by', 'Website', 'Ordered', 'Looked'])});

void main() {
  test('an average stands on its range, and one without a range is only a dot', () {
    final plot = drawn(averages);
    expect(toldBy(plot), ['Mon, Average 12', 'Tue, Average 25', 'Sun, Average 18']);
    // Two ranges, each with a short line at both ends, and three dots.
    expect(countOf(pathsOf(plot, 'whiskers').join(), 'M'), 6);
    expect(countOf(pathsOf(plot, 'signs').join(), 'M'), 3);
    expect(boxesOf(plot), hasLength(3));
    expect(boxesOf(plot).every((box) => box.high > 9), isTrue);
    expect(toldBy(drawn(looked(averages, {'order': ['Sun', 'Mon']}))), ['Sun, Average 18', 'Mon, Average 12']);
    expect(toldBy(closer(averages, plot.right * 0.4, plot.right)), ['Tue, Average 25', 'Sun, Average 18']);
  });

  test('estimates stand on their ranges, with the overall one as a diamond', () {
    final plot = drawn(shops);
    expect(labelsOf(plot), ['Harbour', '+8', 'Station', '-3', 'Overall', '+6', 'the same', '-10', '10']);
    expect(toldBy(plot), ['Harbour, percent 8', 'Station, percent -3', 'Overall, percent 6']);
    // The dashed line is above its words.
    expect(numbersAt(pathsOf(plot, 'rule').first, 'M').first, about(plot.labels.firstWhere((one) => one.words == 'the same').x, 0.1));
    final [squares, diamond] = pathsOf(plot, 'bars');
    expect((countOf(squares, 'M'), countOf(diamond, 'L')), (2, 3));
    // Nothing reaches the numbers on the right.
    expect(numbersAt(pathsOf(plot, 'whiskers').first, 'H').every((x) => x < 300 - 2 * 6.6), isTrue);
    expect(plot.partOf, null);
  });

  test('other names, another order and own colours hold for estimates', () {
    final plot = drawn(looked(shops, {'order': ['Overall', 'Harbour'], 'names': {'Overall': 'All shops'}, 'colours': {'Harbour': 'orange'}, 'format': '0%'}));
    expect(labelsOf(plot).take(4), ['All shops', '+600%', 'Harbour', '+800%']);
    expect(coloursOf(plot, 'bars'), ['seriesOrange', 'text']);
  });

  test('twice as much is as far from no difference as half of it', () {
    Plot of(List<(num, num, num)> all, {bool isRatio = true, double wide = 300}) => drawn(chartWith([estimates(all, isRatio: isRatio)], {'up': wordsAxis(['a'])}), wide);
    final plot = of([(0.25, 0.5, 4)], wide: 330), x = {for (final one in plot.labels) if (one.y > plot.bottom) one.words: one.x};
    expect(x.keys.toSet(), {'0.5', '2', 'the same'});
    expect(x['the same']! * 2 - x['0.5']! - x['2']!, about(0, 0.1));
    expect(labelsOf(plot), contains('0.5'));
    // From very little to very much, and nothing that differs at all.
    expect(labelsOf(of([(1e-9, 1, 1e9)])).length, lessThanOrEqualTo(8));
    of([(0, 0, 0)], isRatio: false);
  });

  test('who still is there goes down in steps from 100%, with its band', () {
    final plot = drawn(stays);
    expect(toldBy(plot), ['months 0, Share 100%', 'months 1, Share 75%', 'months 3, Share 37.5%', 'months 4, Share 0%']);
    final line = pathsOf(plot, 'line').first, band = pathsOf(plot, 'area').first;
    // It begins on top, and each value holds until the next one.
    final top = plot.top.toInt();
    expect(line, startsWith('M3,${top}V${top}H'));
    expect(countOf(line, 'H'), 3);
    // Four corners below and four above for the two steps, and three times two in all, because the end has none.
    expect(countOf(band, 'L'), 11, reason: band);
    // The last step of the band goes on until the next place.
    expect(band, contains('${plot.hits()[3].at.x.toInt()},'));
    expect(toldBy(closer(stays, plot.right * 0.2, plot.right * 0.8)), ['months 1, Share 75%', 'months 3, Share 37.5%']);
  });

  test('bands are as wide as their amounts and stand on each other at both ends', () {
    final plot = drawn(visits);
    expect(toldBy(plot), [
      'Walked by, visitors 100', 'Walked by to Ordered, visitors 60 of 100, Share of Walked by 60%', 'Walked by to Looked, visitors 40 of 100, Share of Walked by 40%',
      'Website, visitors 60', 'Website to Ordered, visitors 30 of 100, Share of Walked by 30%', 'Website to Looked, visitors 30 of 100, Share of Walked by 30%',
      'Ordered, visitors 90', 'Looked, visitors 70',
    ]);
    final boxes = boxesOf(plot);
    final [walked, website, ordered, looked] = boxes;
    expect(walked.high / website.high, about(100 / 60));
    expect(boxes.every((box) => box.y >= 0 && box.y + box.high <= plot.height), isTrue);
    // At its beginning, the second band of `Walked by` is below the first one, and at its end on top of the other one.
    String? at(double x, double y) => toldAt(plot, x, y)?.split(',').first;
    expect(at(12, walked.y + walked.high * 0.9), 'Walked by to Looked');
    expect(at(288, looked.y + 5), 'Walked by to Looked');
    expect(at(288, ordered.y + ordered.high - 3), 'Website to Ordered');
    // Between the bands there is nothing.
    expect(at(150, 1), null);
    expect(coloursOf(plot).take(4), ['seriesBlue', 'seriesBlue', 'seriesOrange', 'seriesOrange']);
    expect(plot.partOf, null);
  });

  test('names of places from both sides do not meet, and very small ones have room', () {
    final long = chartWith([
      {'is': 'streams', 'series': 0, 'places': [place(0, 0, 5), place(1, 1, 5)], 'streams': [stream(0, 1, 5)]},
    ], {'up': wordsAxis(['A very long name of a place', 'Another very long name here'])});
    final labels = drawn(long).labels;
    expect(labels[0].x + labels[0].words.length * 6.6, lessThan(labels[2].x - labels[2].words.length * 6.6));
    // One large place and seven that are almost nothing.
    num value(int i) => i < 2 ? 1000 : 0.001;
    final plot = drawn(chartWith([
      {
        'is': 'streams', 'series': 0, 'places': [place(0, 0, 1000), for (var i = 1; i < 9; i++) place(i, 1, value(i))],
        'streams': [for (var i = 1; i < 9; i++) stream(0, i, value(i))],
      },
    ], {'up': wordsAxis([for (var i = 0; i < 9; i++) 'p$i'])}));
    final ys = [for (final one in plot.labels) if (one.words.startsWith(RegExp('p[1-8]'))) one.y]..sort();
    expect(ys, hasLength(8));
    for (var i = 1; i < ys.length; i++) {
      expect(ys[i] - ys[i - 1], greaterThanOrEqualTo(13));
    }
    expect(ys.last, lessThanOrEqualTo(plot.height + 1));
    expect(boxesOf(plot).every((box) => box.high >= 1 && box.y + box.high <= plot.height), isTrue);
    // Also a thin one can be found.
    expect(Awake(plot).hits, hasLength(17));
  });

  test('only some places in another order keep what goes between them', () {
    final plot = drawn(looked(visits, {'order': ['Website', 'Walked by', 'Ordered'], 'names': {'Ordered': 'Bought'}, 'colours': {'Website': 'teal'}}));
    expect(toldBy(plot).map((one) => one.split(',').first), ['Website', 'Website to Bought', 'Walked by', 'Walked by to Bought', 'Bought']);
    expect(coloursOf(plot, 'streams'), contains('seriesTeal'));
    expect(whyNot(looked(visits, {'order': ['Ordered']})), isNot('it can be drawn'));
  });
}
