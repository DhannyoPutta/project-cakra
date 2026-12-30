import 'package:cakrawala_app/core/door.dart' show Json;
import 'package:cakrawala_app/parts/chart/closer.dart';
import 'package:cakrawala_app/parts/chart/figure.dart';
import 'package:flutter_test/flutter_test.dart' hide within;

import 'making.dart';

List<String> heads(Json chart) => [for (final hit in drawn(chart).hits()) hit.tell().head];
Json closer(Json chart, Part part) => closerTo(Chart(chart), part).json;

/// What is between these two shares of the width.
Part? partOf(Json chart, double from, double to) => switch (drawn(chart)) { final plot => plot.partOf!(plot.right * from, plot.right * to) };

/// What shows after dragging between them.
Json dragged(Json chart, double from, double to) => closer(chart, partOf(chart, from, to)!);

final tens = [for (var i = 0; i <= 10; i++) [i, i * i]];
final dots = chartWith([{'is': 'dots', 'series': 0, 'points': tens}]);

void main() {
  test('a drag over points shows those between its ends, and the scale beside them stays', () {
    final near = dragged(dots, 0.18, 0.62);
    expect(heads(near), ['2', '3', '4', '5', '6']);
    List<String> beside(Json chart) => [for (final one in drawn(chart).labels) if (one.x == 300) one.words];
    expect(beside(near), beside(dots));
    expect(drawn(near).newest().map((one) => one.json), [said('', '5 of 11 points')]);
    // One just beside the end is not there, also if it would have room.
    expect(heads(closer(dots, (from: 1.99, to: 5.99, up: (from: 0, to: 100, ticks: [0, 100])))), ['2', '3', '4', '5']);
    // Drawn from the right to the left it is the same.
    expect(heads(dragged(dots, 0.62, 0.18)), ['2', '3', '4', '5', '6']);
  });

  test('a drag over nothing, or over everything, changes nothing', () {
    expect(partOf(dots, 0.62, 0.67), null);
    expect(drawn(dots).partOf!(-20, 400), null);
    // One value makes no line.
    expect(partOf(chartWith([{'is': 'line', 'series': 0, 'points': tens, 'is_dashed': false, 'is_guide': false}]), 0.28, 0.32), null);
  });

  test('bars of groups stay whole, with their own colours, lines and notes', () {
    final chart = chartWith([
      {'is': 'bars', 'series': 0, 'points': [[0, 1], [1, 2], [2, 3], [3, 4], [4, 5]]},
      {'is': 'zone', 'is_upright': true, 'from': 0, 'to': 2, 'name': 'calm', 'colour': 'grey'},
      {'is': 'note', 'at': 2, 'up': 1, 'text': 'rain'}, {'is': 'note', 'at': 4, 'up': 1, 'text': 'far'},
    ], {'across': wordsAxis(['Mon', 'Tue', 'Wed', 'Thu', 'Fri'], 'day'), 'finish': {'tints': <int, String>{2: 'orange'}}});
    final near = dragged(chart, 0.25, 0.75);
    expect(heads(near), ['Tue', 'Wed', 'Thu']);
    expect(Chart(near).marks.skip(1).map((mark) => mark.json), [
      {'is': 'zone', 'is_upright': true, 'from': 0, 'to': 1, 'name': 'calm', 'colour': 'grey'}, {'is': 'note', 'at': 1, 'up': 1, 'text': 'rain'},
    ]);
    expect(Chart(near).finish.tints?[1], 'orange');
    // A part of the part.
    expect(heads(closer(chart, within(Chart(chart), partOf(chart, 0.25, 0.75), partOf(near, 0.6, 1)!))), ['Thu']);
  });

  test('bars beside each other end where one of them ends', () {
    final bins = [for (var i = 0; i < 5; i++) {'from': i * 2, 'to': i * 2 + 2, 'value': i + 1, 'said': <Json>[]}];
    final (:from, :to, up: _) = partOf(chartWith([{'is': 'bins', 'series': 0, 'bins': bins}]), 0.25, 0.75)!;
    expect((from, to), (2, 8));
  });

  test('on a scale of tens the ends are where the pointer was', () {
    final tens = {'is': 'dots', 'series': 0, 'points': [[1, 1], [10, 2], [100, 3], [1000, 4], [10000, 5]]};
    final (:from, :to, up: _) = partOf(chartWith([tens], {'across': {...aNumber, 'is_log': true}}), 0.25, 0.75)!;
    expect(from, about(10, 1));
    expect(to, about(1000, 100));
  });
}
