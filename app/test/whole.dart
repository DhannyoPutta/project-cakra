// The board of a project in a window, on a core that is made up: it answers with what the test
// says, and keeps what it was asked.

import 'dart:async';
import 'dart:convert';

import 'package:cakrawala_app/board.dart';
import 'package:cakrawala_app/core/door.dart';
import 'package:cakrawala_app/core/server.dart';
import 'package:cakrawala_app/panel/areas.dart' show Arrangement, Part, usual;
import 'package:cakrawala_app/panel/arranging.dart';
import 'package:cakrawala_app/parts/tabs.dart' show Tab;
import 'package:cakrawala_app/projects.dart' show Leave;
import 'package:cakrawala_app/state.dart';
import 'package:cakrawala_app/story/on_board.dart' show Telling;
import 'package:flutter/gestures.dart' show PointerDeviceKind;
import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart' hide Canvas;
import 'package:flutter_test/flutter_test.dart';

import 'cafe.dart';
import 'canvas/bed.dart' as bed;
import 'history/history_test.dart' show listJson, past;
import 'see.dart';

/// A picture of one point.
final onePoint = base64Decode('iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNkYPhfDwAChwGA60e6kgAAAABJRU5ErkJggg==');

const _rows = {
  'columns': [{'name': 'day', 'type': 'date'}, {'name': 'cups', 'type': 'int'}], 'more_columns': 0,
  'rows': [['2026-12-01', '12'], ['2026-12-02', '14']], 'has_more': false,
  'all_rows': 2, 'fits': null, 'weight': null,
};

const _figure = {
  'is': 'chart', 'about': 'cups by product', 'answers': 'place', 'bars': 'beside', 'left_out': <Object>[], 'now': <Object>[],
  'series': [{'colour': 'blue', 'name': 'cups'}],
  'across': {'is': 'words', 'name': null, 'words': ['coffee', 'tea']}, 'up': {'is': 'number', 'is_whole': false, 'name': null, 'from': null, 'to': null},
  'marks': [{'is': 'bars', 'series': 0, 'points': [[0.0, 2975.0], [1.0, 1195.0]]}],
};

class Whole extends Door {
  Whole() : super('http://127.0.0.1:1/#key=abc');

  /// Gives an answer, or `null` for the usual one, or throws. A path has no `?…` here.
  FutureOr<Object?> Function(String path, Object? body)? answer;
  FutureOr<Uint8List> Function(String path)? file;

  /// What was sent, without what was only looked at.
  final sent = <(String path, Object body)>[];
  final looked = <String>[];
  final _news = <StreamController<Event>>[];
  bool isClosed = false;

  /// All that the core tells about the projects that show. The newest line counts.
  final followed = <String>[];

  void say(String name, Object data) => _news.last.add((name: name, data: jsonEncode(data)));

  /// The core is not there any more.
  void end() => _news.last.addError(const Refusal('trouble', 'Cakrawala does not answer. It may have ended; then start it again'));

  Object _usual(String path) => switch (path.split('/').last) {
    'look' => const {'theme': 'dark'},
    'parts' || 'known' || 'data' => const <Object>[],
    'rows' => _rows,
    'figure' => _figure,
    'text' => const {'text': '2026-12-19', 'has_more': false},
    'log' => const {'when': 'today 04:22', 'text': 'baked', 'instead': null, 'has_more': false},
    'why' => const {'text': 'Nothing changed since its last run.'},
    'change' => const {'undo': null},
    'places' || 'wires' => const {'placed': 99},
    'terminal' => const {'shell': 1},
    'history' => listJson([2, 1]),
    '1' || '2' => {...cafeWith(), 'past': past(int.parse(path.split('/').last))},
    _ => const <String, Object>{},
  };

  Future<dynamic> _hear(String path, Object? body, Signal? signal) async {
    final plain = path.split('?').first, said = await answer?.call(plain, body) ?? _usual(plain);
    if (signal?.isOver ?? false) throw const Aborted();
    return jsonDecode(jsonEncode(said));
  }

  @override
  Future<dynamic> get(String path, {Signal? signal}) {
    looked.add(path);
    return _hear(path, null, signal);
  }

  @override
  Future<dynamic> deliver(String path, Object body, {String? type, Signal? signal}) {
    sent.add((path, body));
    return _hear(path, body, signal);
  }

  @override
  Future<Uint8List> bytes(String path, {Signal? signal}) async {
    looked.add(path);
    return await file?.call(path.split('?').first) ?? onePoint;
  }

  @override
  Stream<Event> events(String path, {Signal? signal}) {
    followed.add(path);
    final news = StreamController<Event>();
    unawaited(signal?.over.then((_) => news.close()));
    // What a shell says comes on lines of its own.
    if (path.startsWith('/api/changes')) _news.add(news);
    return news.stream;
  }

  @override
  Future<Stream<Event>> line(String path, {Signal? signal}) async => events(path, signal: signal);

  @override
  void close() => isClosed = true;

  /// What was sent to a path that ends like this.
  List<Object> to(String end) => [for (final (path, body) in sent) if (path.endsWith(end)) body];
}

/// A project as the core says it, with some steps that are different.
Json cafeWith({Json changed = const {}, Map<String, Json> steps = const {}, List<String> without = const []}) {
  final state = cafeState().json;
  return {
    ...state,
    'steps': [for (final step in (state['steps'] as List).cast<Json>()) if (!without.contains(step['name'])) {...step, ...?steps[step['name']]}],
    ...changed,
  };
}

/// Only a mistake, and nobody knows the steps.
const broken = {
  'steps': null, 'wires': <Object>[], 'order': <String>[], 'overall': null, 'warnings': <Object>[],
  'mistakes': [{'file': 'cakrawala.toml', 'line': 3, 'message': 'unknown key `cod`'}],
};

/// The board of one project, and what the test does with it.
class OneBoard {
  OneBoard(this.tester, {this.hasTerminal = false, Part? areas}) : arranging = Arranging(Whole(), Arrangement.of(areas ?? usual(), isHidden: false));

  final WidgetTester tester;
  final bool hasTerminal;
  final core = Whole();
  final Arranging arranging;
  final isTelling = Telling();
  final leaving = <int, Leave>{};
  late final server = Server(core, 1, ears: (at, spot, signal) => (heard..add(at), Stream<Json>.fromFuture(signal.over.then((_) => const {})).skip(1)).$2);

  /// The projects whose terminals somebody listened to.
  final heard = <int>[];
  final _state = ValueNotifier<Project?>(null);

  Future<void> open([Json? state, Size size = const Size(1440, 900), String theme = 'dark']) async {
    _state.value = Project(state ?? cafeWith());
    addTearDown(() async {
      // What ends with it has to end within the test.
      arranging.dispose();
      isTelling.dispose();
      _state.dispose();
    });
    await show(tester, ValueListenableBuilder(valueListenable: _state, builder: (_, state, _) => Board(
      at: 1, state: state!, server: server, arranging: arranging, hasTerminal: hasTerminal, isTelling: isTelling, leaving: leaving, isUnderTab: true,
    )), size: size, theme: theme);
    await settle(tester);
  }

  /// What the core says next.
  Future<void> say(Json state) async {
    _state.value = Project(state);
    await settle(tester);
  }

  Future<void> close() async {
    await tester.pumpWidget(const SizedBox());
    await tester.pump(const Duration(seconds: 10));
  }
}

/// Until nothing asks the core any more, also what was asked because of an answer.
Future<void> settle(WidgetTester tester) async {
  for (var i = 0; i < 8; i++) {
    await tester.pump(const Duration(milliseconds: 40));
  }
}

extension Hands on WidgetTester {
  /// A real click with the mouse in the middle of it.
  Future<void> hit(Finder what) async {
    await tapAt(getCenter(what), kind: PointerDeviceKind.mouse);
    await settle(this);
  }

  Future<void> hitWords(String words) => hit(find.text(words).hitTestable().first);

  Future<void> clickCard(String name) async {
    await tapAt(bed.Board(this).gripOf(name), kind: PointerDeviceKind.mouse);
    await settle(this);
  }

  Future<void> keyOf(LogicalKeyboardKey key) async {
    await sendKeyEvent(key);
    await settle(this);
  }
}

/// A tab of the panel.
Finder tab(String name) => find.byWidgetPredicate((one) => one is Tab && one.key == ValueKey(name));

/// All that can be read now.
String allWords(WidgetTester tester) => [
  for (final one in tester.widgetList<RichText>(find.byType(RichText).hitTestable())) one.text.toPlainText(includePlaceholders: false),
].join('\n');
