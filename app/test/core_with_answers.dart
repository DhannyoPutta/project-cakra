// A core that is made up: it remembers what it was asked, and answers with what the test says.

import 'dart:async';

import 'package:cakrawala_app/core/door.dart';
import 'package:cakrawala_app/core/server.dart';

class MadeUp extends Door {
  MadeUp([this.answer = _nothing]) : super('http://127.0.0.1:1/#key=abc');

  /// Gives the answer to a path and what was sent with it, or throws one.
  FutureOr<Object?> Function(String path, Object? body) answer;
  final asked = <(String path, Object? body)>[];

  /// The project of the tab 4.
  late final server = Server(this, 4);

  static Object? _nothing(String path, Object? body) => const <String, Object>{};

  @override
  Future<dynamic> get(String path, {Signal? signal}) async => await answer(path, null);

  @override
  Future<dynamic> post(String path, Object body, {String? type, Signal? signal}) async {
    asked.add((path, body));
    return await answer(path, body);
  }
}

/// Lets all that waits go on.
Future<void> soon() => Future<void>.delayed(Duration.zero);
