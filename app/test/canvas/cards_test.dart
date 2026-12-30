import 'dart:ui';

import 'package:cakrawala_app/canvas/cards.dart';
import 'package:cakrawala_app/canvas/grid.dart';
import 'package:cakrawala_app/look/theme.dart' show simple;
import 'package:flutter_test/flutter_test.dart';

import 'made_up.dart';

final _results = [table('cups'), (name: 'busiest', shape: 'value')];
Card _card({
  String name = 'forecast', String kind = 'python', Grade? grade = (word: 'Light', tone: 'light'), String? growth = 'O(n)', String? work = '14 MB',
  List<Port>? inputs, List<Port>? results, CardLook? look, Foot foot = noFoot, bool isWrong = false, Size? chart,
}) => Card(
  name: name, kind: kind, grade: grade, growth: growth, work: work == null ? null : (text: work, isGuess: false),
  inputs: inputs ?? [table('daily')], results: results ?? _results, look: look, foot: foot, isWrong: isWrong, chart: chart,
);
Foot _foot(String mark, String text) => (mark: mark, tone: null, text: text, seconds: null);

void main() {
  test('a card is a whole number of squares, however long its names are', () {
    for (final length in [1, 5, 11, 18, 40, 400]) {
      final Size(:width, :height) = _card(name: 'x' * length).size;
      expect((width % square, height % square), (0, 0));
      expect(width, inInclusiveRange(120, 260));
    }
  });

  test('the amount of work has room in the last line, or gives way to how the step stands', () {
    for (final text in ['58 MB', '~228 MB', '1.5 TB']) {
      Card one(Foot foot) => _card(name: 'a', inputs: [], results: [], work: text, foot: foot);
      expect(hasRoom(one(_foot('', 'not run yet'))), isTrue, reason: text);
      expect(hasRoom(one(_foot('✓', '42 rows'))), isTrue, reason: text);
      final long = one(_foot('✗', 'failed a very long time ago'));
      expect(hasRoom(long), isFalse);
      // How it stands changes while it runs, and the card must not jump then.
      expect(long.size, one(noFoot).size);
    }
  });

  test('how long it runs, in the words of the terminal', () {
    expect(
      [0.0, 1.24, 59.94, 59.96, 60.0, 125.0, 3600.0, 7384.0].map(clockOf),
      ['0.0 s', '1.2 s', '59.9 s', '1 min 0 s', '1 min 0 s', '2 min 5 s', '1 h 0 min', '2 h 3 min'],
    );
  });

  test('connection points lie on grid lines, inputs before results', () {
    const at = Offset(40, 100);
    final card = _card();
    expect(inputPoint(card, at, 'daily'), const Offset(40, 160));
    expect(resultPoint(card, at, 'cups'), Offset(40 + card.size.width, 180));
    expect(resultPoint(card, at, 'busiest'), Offset(40 + card.size.width, 200));
  });

  const arrow = Size(6, 10);

  test('a wire between level points is straight and ends at both', () {
    final points = [stopAt(const Offset(0, 60)), stopAt(const Offset(100, 60))];
    expect(pullsOf(points.first, points.last.at), const (Offset(30, 60), Offset(70, 60)));
    final [line, _] = wayOf(points, arrow).computeMetrics().toList();
    expect((line.getTangentForOffset(0)!.position, line.getTangentForOffset(line.length)!.position, line.length), const (Offset(0, 60), Offset(100, 60), 100));
    expect(arrowOf(points, arrow), const [Offset(47, 55), Offset(53, 60), Offset(47, 65)]);
  });

  test('with a card chosen, only the wires of others are calm', () {
    Wire wire(String from, String to) => (from: from, result: 'output', to: to, input: null, label: null);
    final own = wire('daily', 'forecast'), next = wire('sales', 'daily'), other = wire('sales', 'chart-days');
    List<bool> calm(String? chosen, Wire? picked) => [for (final one in [own, next, other]) isCalm(one, chosen, picked)];
    expect(calm(null, null), [false, false, false]);
    expect(calm('daily', null), [false, false, true]);
    // One that somebody clicked is what they look at.
    expect(calm('daily', other), [false, false, false]);
    expect(calm('chart-days', null), [true, true, false]);
  });

  test('far away, a name is as large as fits into its card, and only a very long one is cut', () {
    final a = simpleOf(_card(name: 'a'), simple);
    expect((a.name, a.isLong), (38, false));
    final short = simpleOf(_card(name: 'shopping'), simple), long = simpleOf(_card(name: 'x' * 40), simple);
    expect(short.name > simple.least && short.name < simple.name && !short.isLong, isTrue, reason: '$short');
    expect((long.name, long.isLong), (simple.least, true));
    for (final grade in ['Light', '▲ Extreme', 'Unknown']) {
      final card = _card(name: 'a', grade: (word: grade, tone: 'note'), inputs: [], growth: null, work: null);
      final (:name, :word, isLong: _) = simpleOf(card, simple);
      expect(word * grade.length * 0.5 < card.size.width && name + word < card.size.height, isTrue, reason: grade);
    }
    // Those words need two lines on a small card.
    final wrong = _card(name: 'a', isWrong: true, inputs: [], results: [table('cups')]), said = simpleOf(wrong, simple);
    expect(1.1 * (said.name + 2 * said.word) <= wrong.size.height && said.word >= 18, isTrue, reason: '$said');
    // The title of a chart stands above its picture.
    ({double name, double word, bool isLong}) chart(String kind) => simpleOf(_card(kind: kind, chart: const Size(300, 200)), simple);
    expect((chart('Next week').name, chart('Next week').isLong), (32, false));
    expect((chart('x' * 60).name, chart('x' * 60).isLong), (24, true));
  });

  test('the arrow lies on the wire and points where the data goes', () {
    for (final (from, to) in const [(Offset.zero, Offset(200, 300)), (Offset(0, 300), Offset(200, 0)), (Offset.zero, Offset(60, 200))]) {
      final [one, tip, two] = arrowOf([stopAt(from), stopAt(to)], arrow);
      final back = (one + two) / 2, way = tip - back, whole = to - from;
      expect(way.dx * whole.dx > 0 && way.dy * whole.dy > 0, isTrue);
      expect(((tip + back) / 2 - (from + to) / 2).distance, lessThan(0.1));
    }
  });

  test('a large number has air around it on its card, and is not cut', () {
    Card total(String value) => _card(name: 'total', inputs: [table('visits')], results: [table('output')], look: CardLook.value(value, isOld: false));
    final width = total('69,511,954,813').size.width;
    expect(width, 11 * square);
    expect(isLongValue('69,511,954,813', width), isFalse);
    expect(isLongValue('-9,069,511,954,813', total('-9,069,511,954,813').size.width), isFalse);
  });

  test('two cards that say the same are the same, so that only what changed is drawn again', () {
    expect(_card(), _card());
    expect(_card().hashCode, _card().hashCode);
    for (final other in [_card(name: 'a'), _card(foot: _foot('✓', '42 rows')), _card(look: const CardLook.value('7', isOld: true)), _card().copy(mark: 'new')]) {
      expect(other, isNot(_card()));
    }
  });
}
