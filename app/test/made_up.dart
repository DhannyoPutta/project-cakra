// A core that is made up, for what asks it. Nothing goes over the network.

import 'dart:async';
import 'dart:convert';

import 'package:cakrawala_app/core/door.dart';
import 'package:cakrawala_app/core/server.dart';
import 'package:flutter/foundation.dart';

/// One question: its path without the project, and what came along.
typedef Asked = ({String path, Object? body, Signal? signal});

class MadeUp extends Door {
  MadeUp(this.answer) : super('http://127.0.0.1:1/#key=abc');

  /// Gives an answer, a `Future` of one, or throws.
  FutureOr<Object?> Function(Asked asked) answer;
  final asked = <Asked>[];

  /// All that was asked, as paths.
  List<String> get paths => [for (final one in asked) one.path];

  Future<dynamic> _hear(String path, Object? body, Signal? signal) async {
    final one = (path: path.replaceFirst('/api/at/1', ''), body: body, signal: signal);
    asked.add(one);
    final said = await answer(one);
    if (signal?.isOver ?? false) throw const Aborted();
    return said;
  }

  @override
  Future<dynamic> get(String path, {Signal? signal}) => _hear(path, null, signal);

  @override
  Future<Uint8List> bytes(String path, {Signal? signal}) async => await _hear(path, null, signal) as Uint8List;

  /// A file is `Uint8List` or a stream of its pieces, and anything else is JSON.
  @override
  Future<Coming> fetch(String path, {Object? body, Signal? signal}) async => switch (await _hear(path, body, signal)) {
    final Uint8List file => (isJson: false, bytes: Stream.value(file)),
    final Stream<List<int>> pieces => (isJson: false, bytes: pieces),
    final said => (isJson: true, bytes: Stream.value(utf8.encode(jsonEncode(said)))),
  };

  @override
  Future<dynamic> post(String path, Object body, {String? type, Signal? signal}) => _hear(path, body, signal);
}

/// The project of tab 1 there.
(Server, MadeUp) madeUp(FutureOr<Object?> Function(Asked asked) answer) {
  final door = MadeUp(answer);
  return (Server(door, 1), door);
}

/// Counts how often somebody is told.
class Ear {
  Ear(Listenable to) {
    to.addListener(() => times += 1);
  }
  int times = 0;
}

/// Lets everything go on that waits for nothing but its turn.
Future<void> turns() => Future<void>.delayed(Duration.zero);
