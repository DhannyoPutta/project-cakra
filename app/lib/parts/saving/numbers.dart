// The numbers of a chart as a table, for a file that any other program can open. It reads the
// figure as the core gives it (`parts/chart/figure.dart` has the names of its fields).

import '../../core/door.dart';

/// One value of a row. `of` tells a column that the project named from one of ours that is called
/// the same. The value is a text, a number or nothing.
typedef _Cell = ({String of, String name, Object? value});
typedef _Row = List<_Cell>;

_Row _ours(Json cells) => [for (final MapEntry(:key, :value) in cells.entries) (of: '', name: key, value: value)];
_Row _sayings(Object? said, [String of = 'said']) => [for (final one in _all(said)) (of: of, name: one['name'], value: _plain(one['value']))];
List<Json> _all(Object? list) => (list as List? ?? const []).cast();
Json _without(Json json, Set<String> names) => {for (final MapEntry(:key, :value) in json.entries) if (!names.contains(key)) key: value};

/// CSV, or nothing if there are no numbers. The columns are called like what they are in the chart.
String? numbersOf(Json figure) => switch (figure['is']) {
  'nothing' => null,
  'table' => _written(_ofTable(figure)),
  'text' || 'images' => _ofRows(_ofMarks(figure)),
  'number' => _ofRows(_ofNumber(figure)),
  _ => _ofRows([for (final mark in _all(figure['marks'])) ..._ofMark(mark, figure)]),
};

String? _ofRows(List<_Row> rows) {
  if (rows.isEmpty) return null;
  String columnOf(_Cell cell) => '${cell.of} ${cell.name}';
  final columns = {for (final row in rows) for (final cell in row) columnOf(cell): cell.name};
  final filled = {for (final row in rows) for (final cell in row) if ((cell.value ?? '') != '') columnOf(cell)};
  final seen = columns.keys.where(filled.contains).toList();
  return _written([
    _apart([for (final column in seen) columns[column]!]),
    for (final row in rows)
      if ({for (final cell in row) columnOf(cell): cell.value} case final own) [for (final column in seen) own[column] ?? ''],
  ]);
}

/// The same names, but a second one that is called like one before becomes such as `group 2`.
List<String> _apart(List<String> names) {
  final taken = {...names}, used = <String>{};
  return [
    for (final name in names)
      () {
        var next = name;
        if (used.contains(name)) {
          for (var i = 2; taken.contains(next); i++) {
            next = '$name $i';
          }
        }
        taken.add(next);
        used.add(next);
        return next;
      }(),
  ];
}

String _written(List<List<Object>> lines) => '${lines.map((line) => line.map(_quoted).join(',')).join('\n')}\n';

final _special = RegExp('[",\n\r]');

String _quoted(Object one) {
  final words = _wordsOf(one);
  return _special.hasMatch(words) ? '"${words.replaceAll('"', '""')}"' : words;
}

/// A whole number has no point.
String _digits(num number) => number == 0 ? '0' : '$number'.replaceFirst(RegExp(r'\.0$'), '');

/// What stands in it. A bar or a small histogram only shows a number that is there too.
List<List<Object>> _ofTable(Json sheet) {
  final heads = _all(sheet['heads']), rows = _all(sheet['rows']);
  String headOf(int at, String usual) => heads[at]['name'] == '' ? usual : heads[at]['name'];
  Json cell(Json row, int at) => (row['cells'] as List)[at];
  final seen = [
    for (var at = 0; at < heads.length - 1; at++)
      if (rows.any((row) => const {'value', 'empty', 'amount'}.contains(cell(row, at)['is']))) at,
  ];
  return [
    _apart([headOf(0, 'name'), for (final at in seen) headOf(at + 1, 'value')]),
    for (final row in rows)
      [
        row['name'] as String,
        for (final at in seen) if (cell(row, at) case {'is': 'value' || 'amount', 'value': final Object value}) _plain(value)! else '',
      ],
  ];
}

/// A row for each mark, or for each image that has none.
List<_Row> _ofMarks(Json figure) {
  final series = _all(figure['series']);
  final String kind = figure['kind'];
  _Row kindOf(Json mark) => kind.isEmpty ? const [] : _ours({kind: series[mark['series'] as int]['name']});
  if (figure['is'] == 'text') {
    return [
      for (final piece in _all(figure['pieces']))
        if (piece['mark'] case final Json mark) [..._ours({'words': piece['text']}), ...kindOf(mark), ..._sayings(mark['said'])],
    ];
  }
  final unit = (figure['measure'] as Json?)?['unit'];
  return [
    for (final image in _all(figure['images']))
      if ([..._ours({'file': image['file'], 'name': image['name']}), ..._sayings(image['said'])] case final own)
        ...switch ((_all(image['lines']), _all(image['places']))) {
          (final lines, _) when lines.isNotEmpty => [
            for (final line in lines)
              [...own, ...kindOf(line), ..._ours(_without(line, const {'series', 'said', 'value'})), ..._ours({'length': line['value'], 'unit': unit}), ..._sayings(line['said'])],
          ],
          (_, []) => [own],
          (_, final places) => [
            for (final place in places) [...own, ...kindOf(place), ..._ours(_without(place, const {'series', 'said'})), ..._sayings(place['said'], 'place')],
          ],
        },
  ];
}

List<_Row> _ofNumber(Json figure) {
  final Json? line = figure['line'], change = figure['change'];
  final Json? across = line?['across'];
  return [
    _ours({'what': 'value', 'value': _plain(figure['value'])}),
    if (figure['goal'] != null) _ours({'what': 'goal', 'value': figure['goal']}),
    if (change != null) _ours({'what': 'change', 'value': _plain(change['by'])}),
    if (across != null)
      for (final [at as num, value] in line!['points'] as List)
        [..._ours({'what': 'line'}), (of: 'across', name: across['name'] ?? 'at', value: _placeOn(across, at)), ..._ours({'value': value})],
  ];
}

List<_Row> _ofMark(Json mark, Json chart) {
  final Json across = chart['across'], up = chart['up'];
  final series = _all(chart['series']), names = [for (final one in series) one['name'] as String];
  final first = across['name'] as String? ?? (across['is'] == 'time' ? (across['is_day'] == true ? 'day' : 'time') : 'name');
  final second = up['name'] as String? ?? 'value';
  // One group needs no column that says the same in every row.
  _Row group(Object? index) => series.length > 1 ? _ours({'group': names[index! as int]}) : const [];
  _Row at(Object? place) => [(of: 'across', name: first, value: _placeOn(across, place! as num))];
  _Row height(Object? value, [String name = 'value']) => [(of: 'up', name: name, value: value)];
  _Row value(Object? own) => height(own, first == second ? 'value' : second);
  _Row extra(int of, String name, Object? value) => [(of: '$of', name: name, value: value)];
  Object row(Object? place) => _placeOn(up, place! as num);
  Object? nth(Object? list, int i) => (list as List?)?.elementAtOrNull(i);
  final own = mark['series'];
  // Each of a list as one row.
  List<_Row> each(String field, _Row Function(Json one) of) => [for (final one in _all(mark[field])) of(one)];
  List<_Row> points(_Row Function(int i, num at, List<dynamic> point) of) => [
    for (final (i, point as List) in (mark['points'] as List).indexed) of(i, point[0] as num, point),
  ];

  switch (mark['is']) {
    case 'line' || 'bars':
      if (mark['is_guide'] == true) return const [];
      return points((i, place, point) => [...at(place), ...group(own), ...value(point[1]), ..._ours({'rows': nth(mark['rows'], i)})]);
    case 'dots':
      if (mark['said'] != null) return [for (final said in mark['said'] as List) _sayings(said)];
      return points((i, place, point) => [..._ours({'name': nth(mark['names'], i)}), ...at(place), ...group(own), ...value(point[1])]);
    case 'area':
      return points((_, place, point) => [...at(place), ...group(own), ..._ours({'lower': point[1], 'upper': point[2]})]);
    case 'bins':
      return each('bins', (bin) => [
        ..._ours({'from': _placeOn(across, bin['from']), 'to': _placeOn(across, bin['to'])}), ...group(own), ...height(bin['value']),
      ]);
    case 'boxes':
      Json those(Json box, List<String> names) => {for (final name in names) name: box[name]};
      return switch (mark['style']) {
        'middle' => const [],
        // Its four numbers have names of their own.
        'candle' => each('boxes', (box) => [...at(box['at']), ..._sayings(box['said'])]),
        'range' => each('boxes', (box) => [...at(box['at']), ..._ours({'average': box['middle'], ...those(box, ['low', 'high'])})]),
        _ => each('boxes', (box) => [...at(box['at']), ...group(own), ..._ours(those(box, ['low', 'from', 'middle', 'to', 'high']))]),
      };
    case 'lengths' || 'drops' || 'stages':
      return each('lengths', (one) => [..._ours({'name': row(one['up'])}), ...group(own), ..._ours({'value': one['value']})]);
    case 'cells':
      return each('cells', (cell) => [
        (of: 'up', name: up['name'] ?? 'row', value: row(cell['up'])), ...at(cell['across']), ..._ours({'value': _plain(nth(cell['words'], 0))}),
      ]);
    case 'rule':
      return mark['name'] == '' ? const [] : [_ours({'line': mark['name'], 'at': _placeOn(mark['is_upright'] == true ? across : up, mark['at'])})];
    case 'bubbles':
      return each('bubbles', (one) => [
        ..._ours({'name': one['name']}), ...at(one['at']), ...group(own), ...value(one['value']), (of: 'said', name: mark['size'], value: one['size']),
      ]);
    case 'hexagons':
      return each('hexagons', (one) => [...at(one['at']), ...value(one['value']), ..._ours({'rows': one['rows']})]);
    case 'arrows':
      return each('arrows', (one) => [...at(one['at']), ..._sayings(one['said'])]);
    case 'threads':
      return [
        for (final values in mark['lines'] as List)
          [...group(own), for (final (i, value) in (values as List).indexed) ...extra(i, '${_placeOn(across, i)}', value)],
      ];
    case 'joins':
      return each('joins', (one) => [..._ours({'name': one['name'], 'apart': one['at']}), ..._sayings((one['said'] as List).skip(1).toList())]);
    case 'links':
      return each('links', (one) => _ours({'one': row(one['from']), 'other': row(one['to']), 'value': one['value']}));
    case 'tree':
      // What the model says there. Rare answers have one name together, and each its own.
      Object? says(Json node) => node['series'] == null ? null : node['says'] ?? names[node['series'] as int];
      return each('nodes', (node) => [
        ..._ours({'text': node['text'], if (series.isNotEmpty) 'says': says(node)}),
        if (mark['of'] != '') (of: 'said', name: mark['of'], value: node['amount']),
        if (node['score'] != null) ..._ours({'score': node['score']}),
      ]);
    case 'pairs':
      final columns = _all(mark['columns']);
      return [for (final values in mark['rows'] as List) [for (final (i, column) in columns.indexed) ...extra(i, column['name'], nth(values, i))]];
    case 'reaches':
      return each('reaches', (one) => _ours({'name': row(one['up']), 'from': one['from'], 'to': one['to']}));
    case 'days':
      return each('days', (one) => [..._ours({'day': _timeOf(one['at'], isDay: true)}), ...height(one['value'], mark['ramp']['name'])]);
    case 'spans':
      return each('spans', (one) => [
        ..._ours({'name': row(one['up'])}), ...group(own), ..._ours({'from': _placeOn(across, one['from']), 'to': _placeOn(across, one['to'])}),
      ]);
    case 'ridges':
      return [
        for (final one in _all(mark['ridges']))
          for (final [place, height] in one['points'] as List) [..._ours({'name': row(one['up'])}), ...at(place), ..._ours({'height': height})],
      ];
    case 'ranks':
      return [
        for (final one in _all(mark['ranks']))
          for (final (i, point as List) in (one['points'] as List).indexed) [..._ours({'name': row(one['up'])}), ...at(point[0]), ..._sayings(nth(one['said'], i))],
      ];
    case 'fit':
      return [for (final value in mark['values'] as List) [...group(own), ..._ours({'value': value})]];
    case 'swarms':
      return [
        for (final one in _all(mark['swarms']))
          for (final point in _all(one['points']))
            [..._ours({'name': row(one['up'])}), ...extra(0, mark['adds'], point['adds']), ...extra(1, mark['value'], point['value'])],
      ];
    case 'field':
      final int rows = mark['rows'];
      final num from = mark['from'], wide = mark['wide'], low = mark['low'], high = mark['high'];
      return [
        for (final (i, quieter as num) in (mark['quieter'] as List).indexed)
          [...at(from + (i ~/ rows + 0.5) * wide), ..._ours({mark['unit']: low + (i % rows + 0.5) * high, 'decibels': -quieter})],
      ];
    case 'hills':
      final List<dynamic> places = mark['across'], heights = mark['up'];
      return [
        for (final (i, own) in (mark['values'] as List).indexed)
          if (own != null)
            [
              ...at(places[i % places.length]), (of: 'up', name: up['name'] ?? 'up', value: heights[i ~/ places.length]),
              (of: 'said', name: mark['ramp']['name'], value: own),
            ],
      ];
    case 'corner':
      return [_ours({'line': mark['name'], 'at': _placeOn(across, mark['at'])})];
    case 'moves':
      return each('moves', (one) => [
        ..._ours({'name': row(one['up'])}), ...extra(0, names.elementAtOrNull(0) ?? 'before', one['before']), ...extra(1, names.elementAtOrNull(1) ?? 'after', one['after']),
      ]);
    case 'estimates':
      return each('estimates', (one) => [
        ..._ours({'name': row(one['up'])}), (of: 'across', name: first, value: one['value']), ..._ours({'low': one['from'], 'high': one['to']}),
      ]);
    case 'streams':
      return each('streams', (one) => _ours({'from': row(one['from']), 'to': row(one['to']), 'value': one['value']}));
    case 'falls':
      return each('falls', (one) => [...at(one['at']), ...group(one['series']), ..._ours({'from': one['from'], 'to': one['to']})]);
    case 'slices':
      return each('slices', (one) => [..._ours({'name': names[one['series'] as int]}), ...height(one['value'], mark['name'])]);
    case 'tiles':
      return each('tiles', (one) => _ours({'name': row(one['up']), 'value': one['value']}));
    case 'bands':
      return each('bands', (one) => [
        ..._ours({'first_row': one['first'], 'rows': one['rows']}),
        for (final (i, many) in (one['empty'] as List).indexed) ...extra(i, 'empty in ${_placeOn(across, i)}', many),
      ]);
    // What only helps to read the others: `today`, `zone` and `note`.
    default:
      return const [];
  }
}

Object _placeOn(Json axis, num at) => switch (axis['is']) {
  'words' => (axis['words'] as List).elementAtOrNull(at.toInt()) as String? ?? '',
  'time' => _timeOf(at, isDay: axis['is_day'] == true),
  _ => at,
};

/// As every other program reads it.
String _timeOf(num time, {required bool isDay}) =>
    DateTime.fromMillisecondsSinceEpoch(time.toInt(), isUtc: true).toIso8601String().substring(0, isDay ? 10 : 19);

Object? _plain(Object? value) => switch (value) {
  {'rows': final Object rows} => rows,
  {'count': final Object count} => count,
  {'percent': final Object percent} => percent,
  {'time': final num time, 'is_day': final bool isDay} => _timeOf(time, isDay: isDay),
  {'from': final Object from, 'to': final Object to} => '${_wordsOf(from)} to ${_wordsOf(to)}',
  _ => value,
};

String _wordsOf(Object one) => one is num ? _digits(one) : '$one';
