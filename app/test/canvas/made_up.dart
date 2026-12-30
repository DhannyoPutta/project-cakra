// Cards and wires that nobody wrote, for trying the canvas. The same number always gives the
// same board. The first ones look like the café example.

import 'dart:math';
import 'dart:ui';

import 'package:cakrawala_app/canvas/cards.dart';
import 'package:cakrawala_app/canvas/grid.dart';
import 'package:cakrawala_app/state.dart' show Knob;

import '../chance.dart';

const _names = ['orders', 'daily', 'forecast', 'clean', 'join_customers', 'report', 'weekly'];
const List<Grade> _grades = [
  (word: 'Light', tone: 'light'), (word: 'Light', tone: 'light'), (word: 'Medium', tone: 'medium'),
  (word: 'Heavy', tone: 'heavy'), (word: 'Extreme', tone: 'extreme'), (word: 'Unknown', tone: 'note'),
];
const List<Port> _ports = [(name: 'output', shape: 'table'), (name: 'busiest', shape: 'value'), (name: 'picture', shape: 'file')];

final _knobs = [
  for (final (i, (name, takes, value)) in const [
    ('days', 'whole', '7'), ('share', 'number', '0.25'), ('with_weekends', 'switch', 'true'),
    ('method', 'one_of', 'mean'), ('title', 'text', 'Sales of the week'), ('lowest', 'number', '1.5'),
  ].indexed)
    Knob({
      'name': name, 'takes': takes, 'value': value, 'usual': value, 'options': takes == 'one_of' ? ['mean', 'median'] : null,
      'is_set': i.isEven, 'can_go_back': true, 'is_extra': false,
    }),
];

typedef Flow = ({List<Card> cards, List<Wire> wires, Map<String, Offset> places});

/// Cards in one column, from top to bottom.
const _perColumn = 10, _air = 3 * square;

Flow madeUp(int count, {bool hasKnobs = false, bool hasCharts = false}) {
  final random = chance(count);
  T pick<T>(List<T> from) => from[random(from.length)];
  final cards = <Card>[], wires = <Wire>[], places = <String, Offset>{};
  final perColumn = min(_perColumn, sqrt(count).ceil());
  var x = 0.0, y = 0.0, widest = 0.0, before = <Card>[], column = <Card>[];
  for (var i = 0; i < count; i++) {
    if (column.length == perColumn) {
      x += widest + 2 * _air;
      (y, widest, before, column) = (0, 0, column, []);
    }
    final name = '${_names[i % _names.length]}_${i + 1}', inputs = <Port>[];
    // About three wires for two cards.
    for (var n = before.isEmpty ? 0 : 1 + random(3); n > 0; n--) {
      final from = pick([for (final card in before) if (card.chart == null) card]);
      final result = pick(from.results), input = '${result.name}_$n';
      inputs.add((name: input, shape: result.shape));
      wires.add((from: from.name, result: result.name, to: name, input: input, label: null));
    }
    final isData = inputs.isEmpty, isChart = hasCharts && !isData && i % 3 == 2;
    final kind = isData ? 'data/orders.csv' : pick(['sql', 'python']), grade = isData ? null : pick(_grades), growth = isData ? null : pick(['O(n)', 'O(n log n)']);
    final work = isData ? null : (text: '${1 + random(900)} MB', isGuess: random(3) == 0);
    final results = isData ? _ports.take(1).toList() : _ports.take(1 + random(3)).toList();
    final look = !isData && random(5) == 0 ? CardLook.value('${random(100)}', isOld: false) : null;
    final card = Card(
      name: name, kind: kind, grade: grade, growth: growth, work: work, inputs: inputs, results: isChart ? const [] : results,
      knobs: hasKnobs && !isData ? _knobs : const [], look: look, foot: (mark: '✓', tone: 'light', text: '${random(9000)} rows', seconds: null),
      chart: isChart ? const Size(300, 200) : null,
    );
    places[name] = Offset(x, y);
    cards.add(card);
    column.add(card);
    y += card.size.height + _air;
    widest = max(widest, card.size.width);
  }
  return (cards: cards, wires: wires, places: places);
}

const Foot noFoot = (mark: '', tone: null, text: '', seconds: null);
Port table(String name) => (name: name, shape: 'table');
