// A view of a project, drawn from its file. Everything comes through the door of the board.

import 'package:flutter/widgets.dart';

import 'chart.dart';
import 'draw.dart';
import 'look.dart' as look;
import 'server.dart';
import 'words.dart';

/// A number of a table: five digits and more get commas.
String separated(String number) => !RegExp(r'^-?[1-9]\d{4,}(\.\d+)?$').hasMatch(number) ? number : number.replaceFirstMapped(RegExp(r'^-?\d+'), (whole) => whole[0]!.replaceAll(RegExp(r'\B(?=(\d{3})+$)'), ','));
bool _isNumber(String type) => RegExp(r'^(U?(TINY|SMALL|BIG|HUGE)?INT(EGER)?|DOUBLE|FLOAT|REAL|DECIMAL\(.*\))$').hasMatch(type.toUpperCase());

/// All that one card needs, read once.
typedef Ready = ({Map card, String? value, Chart? chart, List now, String about, Map? table});

(String, String?) _split(String from) => switch (from.indexOf('.')) {
  < 0 => (from, null),
  final dot => (from.substring(0, dot), from.substring(dot + 1)),
};

Future<List<Ready>> read(Server server, Map view, Map state) async => [for (final Map card in view['cards']) await _read(server, card, state)];

Future<Ready> _read(Server server, Map card, Map state) async {
  Future<dynamic> ask(String step, String what, Map<String, String?> about) => server.get(Uri(path: '/steps/${Uri.encodeComponent(step)}/$what', queryParameters: {for (final one in about.entries) if (one.value case final value?) one.key: value}).toString());
  String? value;
  if (card['value'] case final String from) {
    final (name, result) = _split(from);
    final step = (state['steps'] as List).firstWhere((step) => step['name'] == name);
    final look = (step['looks'] as List).firstWhere((look) => result == null || look['result'] == result);
    value = look['type'] != null && _isNumber(look['type']) ? separated(look['value']) : look['value'];
  }
  Chart? chart;
  var now = const [], about = '';
  if ((card['draw'] as List).isNotEmpty) {
    chart = Chart.ofLayers(card['across'], [
      for (final Map layer in card['draw'])
        (layer, await ask(_split(layer['from']).$1, 'drawn', {'way': layer['way'], 'across': card['across'], 'column': layer['columns'][0], 'upper': (layer['columns'] as List).elementAtOrNull(1), 'result': _split(layer['from']).$2})),
    ]);
  } else if (card['show'] case final Map show) {
    final figure = await server.post('/figure', {'show': {'part': show['part'], 'settings': show['settings']}, 'past': null});
    chart = Chart.ofFigure(figure);
    now = figure['now'];
    about = card['note'] == null ? figure['about'] : '';
  }
  Map? table;
  if (card['table'] case final String from) table = await ask(_split(from).$1, 'rows', {'most': '${card['rows'] ?? 5}', 'result': _split(from).$2});
  return (card: card, value: value, chart: chart, now: now, about: about, table: table);
}

class ViewPage extends StatelessWidget {
  const ViewPage(this.title, this.cards, {super.key, required this.width});
  final String title;
  final List<Ready> cards;
  final double width;

  @override
  Widget build(BuildContext context) {
    // As many beside each other as have 280 each.
    final beside = ((width + 12) / 292).floor().clamp(1, cards.length);
    final slot = (width - 12 * (beside - 1)) / beside, wide = slot.clamp(0, 620).toDouble();
    return Column(crossAxisAlignment: CrossAxisAlignment.start, spacing: 12, children: [Text(title, style: calm(size: 14, weight: FontWeight.w700)), SizedBox(width: width, child: IntrinsicHeight(
      child: Row(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
        for (final (i, ready) in cards.take(beside).indexed)
          Padding(padding: EdgeInsets.only(left: i == 0 ? 0 : 12), child: SizedBox(width: slot, child: Align(alignment: Alignment.topLeft, widthFactor: 1, child: CardView(ready, width: wide)))),
      ]),
    ))]);
  }
}

class CardView extends StatelessWidget {
  const CardView(this.ready, {super.key, required this.width});
  final Ready ready;
  final double width;

  @override
  Widget build(BuildContext context) {
    final (:card, :value, :chart, :now, :about, :table) = ready;
    final soft = calm(colour: look.soft), inner = width - 32;
    final plot = chart == null ? null : plotOf(chart, inner, 162);
    Widget gap(double high) => SizedBox(height: high);
    final said = <(String, String)>[
      if (plot != null && now.isEmpty) ...[
        ('', plot.placeOf(plot.ats.last, false)),
        for (final (:name, :words, colour: _) in plot.tell(plot.ats.last).rows) (name, words),
      ] else for (final one in now) (one['name'], valueWords(one['value'])),
    ];
    return Container(
      width: width,
      constraints: const BoxConstraints(minHeight: double.infinity),
      padding: const EdgeInsets.symmetric(horizontal: 16, vertical: 12),
      decoration: BoxDecoration(color: look.card, borderRadius: BorderRadius.circular(8)),
      child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
        Text(card['title'] ?? '', style: calm(weight: FontWeight.w600)),
        if (value != null) ...[
          gap(8),
          SizedBox(height: 22, child: Row(crossAxisAlignment: CrossAxisAlignment.baseline, textBaseline: TextBaseline.alphabetic, children: [
            Text(value, style: calm(size: 16, line: 20, weight: FontWeight.w600)),
            const SizedBox(width: 7.6),
            Text(card['note'] ?? '', style: soft),
          ])),
        ] else if (card['note'] case final String note) Text(note, style: soft),
        if (about != '') Text(about, style: soft),
        if (chart != null && plot != null) ...[
          gap(8),
          if (chart.marks.length > 1) ...[
            Row(children: [for (final (i, mark) in chart.marks.indexed) ...[
              if (i > 0) const SizedBox(width: 12),
              Container(width: 12, height: 3, color: hues[mark.hue]),
              const SizedBox(width: 8),
              Text(mark.name, style: soft),
            ]]),
            gap(10.5),
          ],
          ChartView(chart, plot),
          // Beside a higher card, this stands at the end, so that both are on one line.
          if (card['table'] == null && card['text'] == null) const Spacer() else gap(8),
          Row(children: [for (final (i, (name, words)) in said.indexed) ...[
            if (i > 0) const SizedBox(width: 12),
            if (name != '') Text('$name ', style: soft),
            Text(words, style: name == '' ? soft : calm(colour: look.soft, weight: FontWeight.w700)),
          ]]),
        ],
        if (table != null) ...[
          gap(8),
          _table(table, inner),
          if (table['has_more']) ...[
            gap(8),
            Text(table['all_rows'] == null ? 'The first ${table['rows'].length} rows' : '${table['rows'].length} of ${numberWords(table['all_rows'])} rows', style: calm(colour: look.soft, size: 12.5, line: 18)),
          ],
        ],
        if (card['text'] case final String text) ...[gap(8), Text(text, style: soft)],
      ]),
    );
  }

  Widget _table(Map table, double width) {
    final columns = (table['columns'] as List).cast<Map>();
    final sides = [for (final column in columns) _isNumber(column['type']) ? Alignment.centerRight : Alignment.centerLeft];
    Widget cell(int i, String words, Color colour) => Container(
      height: 29, alignment: sides[i], padding: EdgeInsets.only(left: i == 0 ? 0 : 16, bottom: 1),
      child: Text(words, style: calm(size: 12.5, colour: colour)),
    );
    return SizedBox(width: width, child: Table(
      border: const TableBorder(horizontalInside: BorderSide(color: look.rowEdge), bottom: BorderSide(color: look.rowEdge)),
      children: [
        TableRow(children: [for (final (i, column) in columns.indexed) cell(i, column['name'], look.soft)]),
        for (final List row in table['rows'])
          TableRow(children: [for (final (i, value) in row.indexed)
            cell(i, value == null ? 'empty' : _isNumber(columns[i]['type']) ? separated(value) : value, value == null ? look.soft : look.text)]),
      ],
    ));
  }
}
