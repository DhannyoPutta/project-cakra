// Which series of a chart somebody left out.

import 'package:cakrawala_app/core/door.dart' show Json;
import 'package:cakrawala_app/parts/chart/figure.dart';
import 'package:cakrawala_app/parts/chart/legend.dart';
import 'package:flutter_test/flutter_test.dart';

import 'making.dart' show chartWith, series;

Json chart(List<String> names, [Json more = const {}]) => chartWith(
  [for (var i = 0; i < names.length; i++) {'is': 'line', 'series': i, 'points': [[0, 1]]}], {'series': [for (final name in names) series(name)], ...more},
);
final three = chart(['Tea', 'Coffee', 'Cocoa']);
Set<String> turn(Json of, Set<String> left, int index) => turned(Chart(of), left, index);
List<String> names(Json of, Set<String> left) => [for (final i in hiddenIn(Chart(of), left)) Chart(of).series[i].name];

void main() {
  test('a series that was left out is known by its name after a run', () {
    final left = turn(three, {}, 1);
    expect(names(three, left), ['Coffee']);
    expect(names(chart(['Coffee', 'Tea']), left), ['Coffee']);
    expect(names(chart(['Tea', 'Water']), left), isEmpty);
    expect(names(three, turn(three, left, 1)), isEmpty);
  });

  test('the only one that is left always shows', () {
    final left = turn(three, turn(three, {}, 0), 1);
    expect(names(three, left), ['Tea', 'Coffee']);
    expect(turn(three, left, 2), same(left));
    expect(names(chart(['Tea']), left), isEmpty);
    // Both were left out, so both show again, and a press leaves out the one that was pressed.
    final two = chart(['Tea', 'Coffee']);
    expect(names(two, left), isEmpty);
    expect(names(two, turn(two, left, 0)), ['Tea']);
    // One without anything drawn does not count.
    const none = <String>{};
    expect(turn({...two, 'marks': (two['marks'] as List).take(1).toList()}, none, 0), same(none));
  });

  test('nothing is left out where no legend could bring it back', () {
    final left = turn(three, {}, 1);
    expect(names({...three, 'finish': {'legend': 'none'}}, left), isEmpty);
    expect(names({...three, 'is_split': true}, left), isEmpty);
  });

  test('two with one name are still two', () {
    final twins = chart(['Tea', 'Tea', 'Coffee']);
    expect(hiddenIn(Chart(twins), turn(twins, {}, 1)), {1});
  });
}
