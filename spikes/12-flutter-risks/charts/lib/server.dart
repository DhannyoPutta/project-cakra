// Talks to `cakrawala board`, with the same calls and the same key as the page.

import 'dart:async';
import 'dart:convert';
import 'dart:io';

class Server {
  Server(String address) {
    final at = Uri.parse(address);
    _key = Uri.splitQueryString(at.fragment)['key']!;
    _start = at.replace(fragment: '').toString().replaceAll('#', '');
  }

  late final String _key, _start;
  final _client = HttpClient()..autoUncompress = true;
  String? _proof;
  int at = 1;

  Future<HttpClientResponse> _ask(String method, String path, [Object? body]) async {
    final request = await _client.openUrl(method, Uri.parse('$_start${path.substring(1)}'));
    request.followRedirects = false;
    request.headers.set('Cakrawala-Key', _key);
    if (body != null) {
      final bytes = utf8.encode(jsonEncode(body));
      request.headers.contentType = ContentType.json;
      request.contentLength = bytes.length;
      request.add(bytes);
    }
    final answer = await request.close();
    final shown = answer.headers.value('Cakrawala-Proof');
    if (answer.statusCode == 200) _proof ??= shown;
    // Another program can get the address when the board is over.
    if (shown != _proof) throw const HttpException('This board has ended.');
    if (answer.statusCode == 200) return answer;
    final said = await utf8.decodeStream(answer);
    throw HttpException(said.startsWith('{') ? (jsonDecode(said) as Map)['message'] ?? said : 'the board answered ${answer.statusCode}');
  }

  Future<dynamic> get(String path) async => jsonDecode(await utf8.decodeStream(await _ask('GET', '/api/at/$at$path')));
  Future<dynamic> post(String path, Object body) async => jsonDecode(await utf8.decodeStream(await _ask('POST', '/api/at/$at$path', body)));

  Future<List<int>> bytes(String path) async => (await _ask('GET', '/api/at/$at$path')).expand((part) => part).toList();

  Stream<(String, dynamic)> changes() => _events('/api/changes?at=$at');
  Future<List<dynamic>> tabs() async {
    await for (final (name, data) in _events('/api/changes')) {
      if (name == 'tabs') return [data];
    }
    return [];
  }

  Stream<(String, dynamic)> shell((int, int)? spot) =>
      _events('/api/at/$at/terminal${spot == null ? '' : '?shell=${spot.$1}&from=${spot.$2}'}');

  Stream<(String, dynamic)> _events(String path) async* {
    final answer = await _ask('GET', path);
    var name = '', data = '';
    await for (final line in answer.transform(utf8.decoder).transform(const LineSplitter())) {
      if (line.startsWith('event: ')) name = line.substring(7);
      if (line.startsWith('data: ')) data += line.substring(6);
      if (line == '') {
        if (name != '') yield (name, jsonDecode(data));
        name = data = '';
      }
    }
  }
}

/// Starts the board and waits until it says its address.
Future<(Process, String)> serve(List<String> words) async {
  final board = await Process.start(Platform.environment['CAKRAWALA'] ?? 'cakrawala', ['board', '--no-open', ...words]);
  final address = Completer<String>();
  board.stdout.transform(utf8.decoder).transform(const LineSplitter()).listen((line) {
    final found = line.split('The board is at ');
    if (found.length == 2 && !address.isCompleted) address.complete(found[1].trim());
  }, onDone: () => address.isCompleted ? null : address.completeError('the board ended'));
  board.stderr.transform(utf8.decoder).listen(stderr.write);
  return (board, await address.future);
}
