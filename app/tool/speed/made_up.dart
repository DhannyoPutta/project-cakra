// A core that is made up, with the café, a project of 300 cards, long files and a shell. Nothing goes over the network.

import 'dart:async';
import 'dart:convert';
import 'dart:typed_data';
import 'dart:ui';

import 'package:cakrawala_app/core/door.dart';
import 'package:cakrawala_app/views/views.dart' show nothingShown;
import 'package:flutter/painting.dart' show TextStyle, TextSpan, TextPainter;

/// The café so often next to itself, with other names, and each with one chart on the canvas.
Json many(Json project, int times) {
  String named(Object? name, int i) => '${name}_$i';
  List<Json> each(String key, Json Function(Json one, int i) change) => [for (var i = 0; i < times; i++) for (final one in (project[key] as List).cast<Json>()) change(one, i)];
  return {
    ...project,
    'name': 'many', 'charts': [
      for (var i = 0; i < times; i++) {
        'name': 'cups_$i', 'title': 'Cups per day', 'version': '1', 'mistake': null,
        'cards': [{...nothingShown.json, 'show': {'part': 'bars', 'settings': {'from': 'daily_$i', 'of': 'cups'}}, 'line': 1, 'mistake': null}],
      },
    ],
    'views': const <Object>[], 'order': [for (var i = 0; i < times; i++) for (final name in project['order'] as List) named(name, i)],
    'wires': each('wires', (one, i) => {...one, 'from': named(one['from'], i), 'to': named(one['to'], i)}),
    'steps': each('steps', (one, i) => {
      ...one, 'name': named(one['name'], i), 'inputs': [for (final input in (one['inputs'] as List).cast<Json>()) {...input, 'from': named(input['from'], i)}],
    }),
  };
}

/// What the core counts for such a chart.
final _figure = {
  'is': 'chart', 'about': 'cups by day', 'answers': 'place', 'bars': 'beside', 'left_out': <Object>[], 'now': <Object>[], 'series': [{'colour': 'blue', 'name': 'cups'}],
  'across': {'is': 'words', 'name': null, 'words': [for (var i = 1; i < 29; i++) 'Dec $i']}, 'up': {'is': 'number', 'is_whole': false, 'name': null, 'from': null, 'to': null},
  'marks': [{'is': 'bars', 'series': 0, 'points': [for (var i = 0; i < 28; i++) [i.toDouble(), 100.0 + i * 97 % 400]]}],
};

/// So many lines that look like work.
String sqlOf(int lines) => _repeat(lines, (i) => switch (i % 10) {
  0 => '-- Part $i: what each city sold, by day and product',
  1 => 'create or replace view part_$i as',
  2 => 'select city, product, date_trunc(\'week\', day) as week,',
  3 => '  count(*) as orders, sum(total_eur) as "total", avg(total_eur) as mean,',
  4 => '  case when total_eur > ${i * 3}.5 then \'large\' else \'small\' end as size',
  5 => 'from orders join cities using (city_id)',
  6 => 'where day >= date \'2026-01-01\' and total_eur > 12.5 /* since',
  7 => '  the change */ and not is_test',
  8 => 'group by all order by week desc;',
  _ => '',
});

String pythonOf(int lines) => _repeat(lines, (i) => switch (i % 10) {
  0 => 'def part_$i(rows, least=${i * 2}):',
  1 => '    """What each city sold,',
  2 => '    by day and product."""',
  3 => '    total = {}  # by city',
  4 => '    for row in rows:',
  5 => '        if row["total"] > least and not row["is_test"]:',
  6 => '            total[row["city"]] = total.get(row["city"], 0) + row["total"]',
  7 => '    print(f"{len(total)} cities", max(total.values(), default=None))',
  8 => '    return total',
  _ => '',
});

String _repeat(int count, String Function(int i) line) => [for (var i = 0; i < count; i++) line(i)].join('\n');

/// With colours and signs from elsewhere, as a build prints them.
String outputOf(int lines) => '${_repeat(lines, (i) => '\x1b[3${i % 6 + 1}m[$i]\x1b[0m \x1b[1mstep ${i % 97}\x1b[0m wrote data/part-${i % 1000}.parquet for München in ${i % 77} ms').replaceAll('\n', '\r\n')}\r\n';

/// A chart as a step draws it.
Future<Uint8List> picture() async {
  final recorder = PictureRecorder(), canvas = Canvas(recorder);
  canvas.drawRect(const Rect.fromLTWH(0, 0, 1000, 600), Paint()..color = const Color(0xffffffff));
  for (var i = 0; i < 40; i++) {
    canvas.drawRect(Rect.fromLTRB(60 + 22.0 * i, 540 - (i * 97 % 400), 76 + 22.0 * i, 540), Paint()..color = const Color(0xff3b82f6));
  }
  TextPainter(text: const TextSpan(text: 'Cups by day', style: TextStyle(fontSize: 30, color: Color(0xff111111))), textDirection: TextDirection.ltr)
    ..layout()
    ..paint(canvas, const Offset(60, 20))
    ..dispose();
  final image = await recorder.endRecording().toImage(1000, 600), bytes = await image.toByteData(format: ImageByteFormat.png);
  image.dispose();
  return bytes!.buffer.asUint8List();
}

class MadeUp extends Door {
  MadeUp(this._picture) : super('http://127.0.0.1:1/#key=abc');
  final Uint8List _picture;

  /// The project as the core has it. It says so again after a card was moved.
  Json project = const {};
  void Function(String state)? onState;
  int _placed = 0;

  /// All that was typed into the shell. It prints that again, as a shell does.
  final typed = StringBuffer();
  StreamController<Event>? _shell;
  int _said = 0;
  bool get hasShell => _shell != null;

  void print(String text) => _shell!.add(pack(text));

  /// What the core sends when the shell prints this. All of it has to be sent, in this order.
  Event pack(String text) {
    final bytes = latin1.decode(utf8.encode(text));
    return (name: 'said', data: jsonEncode({'shell': 1, 'from': _said += bytes.length, 'text': bytes, 'is_start': _said == bytes.length, 'is_past': false, 'is_over': false}));
  }

  void send(Event event) => _shell!.add(event);

  @override
  Future<dynamic> get(String path, {Signal? signal}) async => switch (path.split('?').first.split('/').last) {
    'code' when path.contains('forecast') => {'file': 'nodes/forecast.py', 'text': pythonOf(5000), 'version': '1', 'why': null, 'run': null},
    'code' => {'file': 'nodes/daily.sql', 'text': sqlOf(5000), 'version': '1', 'why': null, 'run': null},
    'rows' => {
      'columns': [{'name': 'day', 'type': 'date'}, {'name': 'cups', 'type': 'int'}], 'more_columns': 0,
      'rows': [for (var i = 1; i < 29; i++) ['2026-12-$i', '$i']], 'has_more': false, 'all_rows': 28, 'fits': null, 'weight': null,
    },
    'parts' || 'known' || 'data' => const <Object>[],
    'text' => const {'text': '2026-12-19', 'has_more': false},
    'log' => const {'when': 'today 04:22', 'text': 'baked', 'instead': null, 'has_more': false},
    'why' => const {'text': 'Nothing changed since its last run.'},
    _ => const <String, Object>{},
  };

  @override
  Future<dynamic> post(String path, Object body, {String? type, Signal? signal}) async {
    // It is another program, so never at once.
    await Future<void>.delayed(const Duration(milliseconds: 1));
    switch (path.split('/').last) {
      case 'places':
        final places = {...project['places'] as Json, ...(body as Json)['cards'] as Json}..removeWhere((_, place) => place == null);
        project = {...project, 'places': places, 'placed': _placed += 1};
        final state = jsonEncode(project);
        Timer.run(() => onState?.call(state));
        return {'placed': _placed};
      case 'figure':
        return _figure;
      case 'terminal':
        return const {'shell': 1};
      case 'keys':
        final text = (body as Json)['text'] as String;
        typed.write(text);
        print(text);
      case 'code':
        return const {'version': '2', 'now': null};
    }
    return const <String, Object>{};
  }

  @override
  Future<Uint8List> bytes(String path, {Signal? signal}) async => _picture;

  @override
  Future<Stream<Event>> line(String path, {Signal? signal}) async {
    final shell = _shell = StreamController<Event>();
    unawaited(signal?.over.then((_) => shell.close()));
    return shell.stream;
  }
}
