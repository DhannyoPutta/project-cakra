// The door of the core (D64): every call that the app makes. Everything needs the key, which
// comes with the address, after the `#`, so that it gets into no log.

import 'dart:async';
import 'dart:convert';
import 'dart:io';
import 'dart:typed_data';

import 'package:flutter/foundation.dart' show protected;

typedef Json = Map<String, dynamic>;

/// An answer that is a no, with a sentence for the user.
class Refusal implements Exception {
  const Refusal(this.error, this.message);

  /// Such as `no_key`, which the app can act on.
  final String error;
  final String message;

  @override
  String toString() => message;
}

/// What to say of anything that went wrong.
String wordsOf(Object error) => switch (error) {
  Refusal(:final message) => message,
  SocketException() || HttpException() || TimeoutException() => 'Cakrawala does not answer. It may have ended; then start it again',
  _ => '$error',
};

/// Whoever asked does not need the answer any more.
class Signal {
  final _over = Completer<void>();
  bool get isOver => _over.isCompleted;
  Future<void> get over => _over.future;
  void abort() => isOver ? null : _over.complete();
}

class Aborted implements Exception {
  const Aborted();
}

/// One message of a stream.
typedef Event = ({String name, String data});

/// An answer that is still on its way.
typedef Coming = ({bool isJson, Stream<List<int>> bytes});

class Door {
  Door(String address, {HttpClient? client}) : _client = client ?? HttpClient() {
    final at = Uri.parse(address);
    _key = Uri.splitQueryString(at.fragment)['key'] ?? '';
    _start = '${at.scheme}://${at.authority}';
    _client.connectionTimeout = const Duration(seconds: 10);
    // The core is on this computer. With a proxy in the settings, the key would leave it.
    _client.findProxy = (_) => 'DIRECT';
  }

  final HttpClient _client;
  late final String _key, _start;

  /// What only our core knows. When it is over, another program can get its address.
  String? _proof;
  bool _isStranger = false;

  Future<HttpClientResponse> _ask(String path, {Object? body, String? type, Signal? signal}) async {
    if (_isStranger) throw _stranger;
    if (signal?.isOver ?? false) throw const Aborted();
    final request = await _client.openUrl(body == null ? 'GET' : 'POST', Uri.parse(_start + path));
    unawaited(signal?.over.then((_) => request.abort(const Aborted())));
    request.followRedirects = false;
    request.headers.set('Cakrawala-Key', _key);
    if (body != null) {
      final bytes = switch (body) { Uint8List() => body, String() => utf8.encode(body), _ => utf8.encode(jsonEncode(body)) };
      request.headers.set(HttpHeaders.contentTypeHeader, type ?? 'application/json');
      request.contentLength = bytes.length;
      request.add(bytes);
    }
    final answer = await request.close();
    final shown = answer.headers.value('Cakrawala-Proof'), isGood = answer.statusCode == 200;
    if (isGood) _proof ??= shown;
    if (shown != _proof) {
      _isStranger = true;
      throw _stranger;
    }
    if (isGood) return answer;
    final said = await utf8.decodeStream(answer);
    Json no = const {};
    try {
      no = jsonDecode(said) as Json;
    } on Object {
      // It is not from our core as we know it.
    }
    throw Refusal(no['error'] as String? ?? 'trouble', no['message'] as String? ?? 'Cakrawala answered ${answer.statusCode}');
  }

  static const _stranger = Refusal('stranger', 'Cakrawala has ended. Start it again');

  Future<dynamic> get(String path, {Signal? signal}) async => jsonDecode(await utf8.decodeStream(await _ask(path, signal: signal)));

  /// What has a `signal` is only a question.
  Future<dynamic> post(String path, Object body, {String? type, Signal? signal}) {
    final answer = deliver(path, body, type: type, signal: signal);
    if (signal == null) {
      late final Future<void> one;
      _sent.add(one = answer.then<void>((_) {}, onError: (_) {}).whenComplete(() => _sent.remove(one)));
    }
    return answer;
  }

  @protected
  Future<dynamic> deliver(String path, Object body, {String? type, Signal? signal}) async =>
      jsonDecode(await utf8.decodeStream(await _ask(path, body: body, type: type, signal: signal)));

  final _sent = <Future<void>>{};

  /// Until nothing that was sent is on its way any more.
  Future<void> arrived() async {
    while (_sent.isNotEmpty) {
      await Future.wait([..._sent]);
      // Some things wait for the one before them, and go only now.
      await Future<void>.delayed(Duration.zero);
    }
  }

  Future<Uint8List> bytes(String path, {Signal? signal}) async {
    final all = BytesBuilder(copy: false);
    await (await _ask(path, signal: signal)).forEach(all.add);
    return all.takeBytes();
  }

  /// An answer as it comes, for what can be larger than the memory: whoever takes it slowly makes the core
  /// wait. If it breaks off, the stream ends with a mistake.
  Future<Coming> fetch(String path, {Object? body, Signal? signal}) async {
    final answer = await _ask(path, body: body, signal: signal);
    return (isJson: answer.headers.contentType?.subType == 'json', bytes: signal == null ? answer : _until(signal, answer));
  }

  /// A request can only be given up before its answer begins. From then on, whoever listens has to stop, and
  /// that closes the line, so that the core stops too.
  static Stream<List<int>> _until(Signal signal, Stream<List<int>> bytes) {
    late final StreamSubscription<List<int>> heard;
    final given = StreamController<List<int>>(sync: true);
    void end() {
      heard.cancel().ignore();
      given.close().ignore();
    }
    heard = bytes.listen(given.add, onError: given.addError, onDone: given.close)..pause();
    given
      ..onListen = heard.resume
      ..onPause = heard.pause
      ..onResume = heard.resume
      ..onCancel = heard.cancel;
    signal.over.then((_) {
      if (given.isClosed) return;
      given.addError(const Aborted());
      end();
    }).ignore();
    return given.stream;
  }

  /// Messages until the stream ends or nobody listens any more.
  Stream<Event> events(String path, {Signal? signal}) async* {
    yield* await line(path, signal: signal);
  }

  /// The same, once the core has answered.
  Future<Stream<Event>> line(String path, {Signal? signal}) async => _eventsIn(await _ask(path, signal: signal));

  Stream<Event> _eventsIn(HttpClientResponse answer) async* {
    var name = '';
    final data = StringBuffer();
    await for (final line in answer.transform(utf8.decoder).transform(const LineSplitter())) {
      if (line.startsWith('event: ')) name = line.substring(7);
      if (line.startsWith('data: ')) data.write(line.substring(6));
      if (line.isNotEmpty) continue;
      if (name.isNotEmpty) yield (name: name, data: data.toString());
      name = '';
      data.clear();
    }
  }

  /// For a browser. It has no key in it.
  String addressOf(String path) => _start + path;

  /// Whoever asks after that hears that the core has ended.
  void close() {
    _isStranger = true;
    _client.close(force: true);
  }
}

String queryOf(Json about) {
  final said = {for (final MapEntry(:key, :value) in about.entries) if (value != null) key: '$value'};
  return said.isEmpty ? '' : '?${Uri(queryParameters: said).query}';
}
