// A small project after a run, with views, charts and a story, exactly as the core told about it.
// `ASK=/some/file` writes down what a test asked that is not here yet.

import 'dart:async';
import 'dart:convert';
import 'dart:io';
import 'dart:typed_data';

import 'package:cakrawala_app/core/door.dart';
import 'package:cakrawala_app/core/server.dart';
import 'package:cakrawala_app/state.dart';

typedef Sent = ({String path, Object? body});

class Told extends Door {
  Told([this.answer]) : super('http://127.0.0.1:1/#key=abc');

  static final _told = jsonDecode(File('test/telling/told.json').readAsStringSync()) as Json;

  /// Gives another answer than the core gave, or nothing. It can throw.
  FutureOr<Object?> Function(String path, Object? body)? answer;

  /// What was sent, and not only asked.
  final sent = <Sent>[];

  late final server = Server(this, 1);

  static Project state([Json changed = const {}]) => Project({...jsonDecode(jsonEncode(_told['/state'])) as Json, ...changed});

  Future<dynamic> _hear(String path, Object? body, Signal? signal) async {
    final short = path.replaceFirst('/api/at/1', ''), name = body == null ? short : '$short ${jsonEncode(body)}';
    if (body != null) sent.add((path: short, body: jsonDecode(jsonEncode(body))));
    final said = await answer?.call(short, body);
    if (signal?.isOver ?? false) throw const Aborted();
    if (said != null) return said;
    if (!_told.containsKey(name)) {
      if (Platform.environment['ASK'] case final file?) File(file).writeAsStringSync('$name\n', mode: FileMode.append);
      throw StateError('nobody told the test about $name');
    }
    final told = jsonDecode(jsonEncode(_told[name]));
    if (told case {'error': final String error, 'message': final String message}) throw Refusal(error, message);
    return told;
  }

  @override
  Future<dynamic> get(String path, {Signal? signal}) => _hear(path, null, signal);

  @override
  Future<dynamic> post(String path, Object body, {String? type, Signal? signal}) => _hear(path, body, signal);

  @override
  Future<Uint8List> bytes(String path, {Signal? signal}) async => base64Decode(await _hear(path, null, signal) as String);
}
