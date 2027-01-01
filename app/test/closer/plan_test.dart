// In which order and where the files of a folder stand on the wall.

import 'package:cakrawala_app/closer/span.dart';
import 'package:cakrawala_app/closer/wall/plan.dart';
import 'package:cakrawala_app/closer/wall/told.dart';
import 'package:cakrawala_app/core/things.dart';
import 'package:flutter_test/flutter_test.dart';

const names = ['cat/1.png', 'cat/2.png', 'cat/10.png', 'dog/3.png', 'dog/4.png', 'x.png'];

/// 2 is a sure mistake, 3 one that is less sure, and nothing is known about the last one.
final told = Told.of(Telling(const {'step': 'guesses', 'file': 'file'}), const {
  'things': [0, 1, 2, 3, 4], 'lost': 1, 'again': 0, 'has_more': false,
  'columns': [
    {'name': 'guess', 'words': ['cat', 'dog'], 'at': [0, 1, 0, 0, 1]},
    {'name': 'sure', 'numbers': [0.9, 0.99, 0.5, 0.6, null]},
  ],
}, names.length);
final columns = [Told.folders(names)!, ...told.columns];

List<List<int>> membersOf(Plan plan) => [for (final one in plan.groups) one.members.toList()];

void main() {
  test('a guess is compared with the folder that says what it is', () {
    final pair = pairIn(columns)!;
    expect((pair.truth.name, pair.guess.name), ('folder', 'guess'));
    expect([for (var i = 0; i < names.length; i++) isWrong(pair, i)], [false, true, false, true, false, null]);
    expect(pairIn(told.columns), null);
  });

  test('groups are counted, and what belongs to none comes last', () {
    final plan = Plan(names, columns, const Order(group: 'folder'));
    expect([for (final one in plan.groups) (one.name, one.members.length, one.wrong)], [('cat', 3, 1), ('dog', 2, 1), (null, 1, 0)]);
    expect((plan.many, plan.wrong), (6, 2));
    expect(membersOf(plan.only('dog')), [[3, 4]]);
  });

  test('only the files of the table can stand there', () {
    expect(membersOf(Plan(names, columns, const Order(isOnlyTold: true), told: told)), [[0, 1, 2, 3, 4]]);
    expect(Plan(names, columns, const Order(), told: told).many, 6);
  });

  test('the surest mistakes come first, and then the least sure ones that are right', () {
    expect(membersOf(Plan(names, columns, const Order(by: Order.byMistake))), [[1, 3, 2, 0, 4, 5]]);
  });

  test('numbers go both ways, and what has none stays last', () {
    expect(membersOf(Plan(names, columns, const Order(by: 'sure'))), [[2, 3, 0, 1, 4, 5]]);
    expect(membersOf(Plan(names, columns, const Order(by: 'sure', isDown: true))), [[1, 0, 3, 2, 4, 5]]);
  });

  test('groups can be what it is and what the guess is', () {
    final plan = Plan(names, columns, const Order(group: Order.pairs, isOnlyWrong: true));
    expect([for (final one in plan.groups) one.name], ['cat → dog', 'dog → cat']);
  });

  test('words are found in names and in what is said', () {
    expect(membersOf(Plan(names, columns, const Order(find: 'DOG'))), [[1, 3, 4]]);
    expect(Plan(names, columns, const Order(find: 'nothing')).many, 0);
  });

  test('each file has a place on the wall, and each place its file', () {
    final plan = Plan(names, columns, const Order(group: 'folder')), wall = Wall(plan, wide: 100, tile: 40, hasHeads: true);
    expect((wall.across, wall.size), (2, 49));
    for (var place = 0; place < plan.many; place++) {
      final (:x, :y) = wall.spotOf(place);
      expect(wall.placeAt(x + 1, y + 1), place);
    }
    expect(wall.placeAt(60, wall.spotOf(2).y + 1), null, reason: 'the last row of the first group has only one');
    expect(wall.placeAt(5, 3), null, reason: 'the name of the group');
    expect(wall.seenIn(0, wall.high), (from: 0, to: 6));
    expect(wall.seenIn(0, 40), (from: 0, to: 2));
  });

  test('the arrow keys go on in the next group', () {
    final wall = Wall(Plan(names, columns, const Order(group: 'folder')), wide: 100, tile: 40, hasHeads: true);
    expect(wall.step(1, down: 1), 2, reason: 'the last row is shorter');
    expect(wall.step(2, down: 1), 3);
    expect(wall.step(4, down: -1), 2);
    expect((wall.step(0, across: -1), wall.step(5, down: 1)), (0, 5));
  });

  test('half a million files are in order in a moment', () {
    final many = [for (var i = 0; i < 500000; i++) '${i % 100}/$i.png'];
    final clock = Stopwatch()..start(), plan = Plan(many, [Told.folders(many)!], const Order(group: 'folder'));
    final wall = Wall(plan, wide: 1000, tile: 24, hasHeads: true);
    expect(wall.placesIn(50, wall.topOf(50), wall.topOf(50) + 100).from, 250000);
    expect(clock.elapsedMilliseconds, lessThan(3000));
  });

  test('what shows of a long line stays within it', () {
    final span = Span(1000)..zoom(10, 0.5);
    expect((span.from, span.to), (450, 550));
    span.move(-900);
    expect((span.from, span.to), (0, 100));
    span.zoom(1000);
    expect(span.long, 1);
    span.bring(700);
    expect(span.from, 699.5);
    span.showAll();
    expect(span.isAll, true);
    expect([stepFor(1000, 10), stepFor(7, 5), stepFor(0.3, 4)], [100, 2, closeTo(0.1, 1e-9)]);
  });
}
