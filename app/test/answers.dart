// A core that is only made up: it says what a test wants, and remembers what it was asked.

import 'dart:async';
import 'dart:typed_data';

import 'package:cakrawala_app/core/door.dart';
import 'package:cakrawala_app/core/server.dart';

class Answers extends Server {
  Answers({this.onPost, this.onFile, int at = 1, int? past}) : super(Door('http://127.0.0.1:1/#key=x'), at, past: past);

  /// Every answer waits for the test if this gives something that is not done yet.
  final FutureOr<Object?> Function(String path, Object body)? onPost;
  final FutureOr<Uint8List> Function(String step, String? result)? onFile;
  final posts = <(String path, Object body)>[];
  final files = <String>[];

  @override
  Future<dynamic> post(String path, Object body, {Signal? signal}) async {
    posts.add((path, body));
    return await onPost?.call(path, body);
  }

  @override
  Future<Uint8List> fetchFile(String step, String? result, {Signal? signal}) async {
    files.add('$step $result');
    return await onFile!(step, result);
  }
}
