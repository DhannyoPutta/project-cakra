import 'dart:async';
import 'dart:convert';
import 'dart:io';

import 'package:cakrawala_app/core/door.dart';
import 'package:cakrawala_app/core/server.dart';
import 'package:cakrawala_app/look/mixing.dart';
import 'package:cakrawala_app/look/path.dart';
import 'package:cakrawala_app/look/theme.dart';
import 'package:cakrawala_app/look/wear.dart';
import 'package:cakrawala_app/names.dart';
import 'package:flutter/widgets.dart';
import 'package:flutter_test/flutter_test.dart';

import 'see.dart';

/// A made-up core that answers with what `answer` says.
Future<(Door, HttpServer)> core(Future<void> Function(HttpRequest) answer) async {
  final server = await HttpServer.bind('127.0.0.1', 0);
  server.listen(answer);
  return (Door('http://127.0.0.1:${server.port}/#key=abc'), server);
}

void say(HttpRequest request, Object body, {int status = 200, String? proof = 'p1'}) {
  request.response.statusCode = status;
  if (proof != null) request.response.headers.set('Cakrawala-Proof', proof);
  request.response.write(jsonEncode(body));
  request.response.close();
}

void main() {
  test('every sign can be drawn', () {
    for (final sign in [Signs.toLeft, Signs.more, Signs.looks, Signs.star, Signs.close, Signs.filter, for (final icon in icons.values) icon.solid]) {
      final bounds = pathOf(sign).getBounds();
      expect(bounds.left >= 0 && bounds.top >= 0 && bounds.right <= 16 && bounds.bottom <= 16 && !bounds.isEmpty, isTrue, reason: '$sign $bounds');
    }
  });

  test('looks are read as the page reads them', () {
    expect(readLooks({'theme': 'pink', 'dark': 'Navy', 'light': 'Nowhere'}).canvas, {'dark': 'Navy', 'light': 'Silver'});
    expect(readLooks({'light': '#a1b2C3'}).canvas['light'], '#a1b2C3');
    final own = canvasOn(readColour('#204060'));
    expect(contrast(own.wire, own.back) >= 3, isTrue);
    expect(readLooks({}).copy(theme: 'light', canvas: {'dark': 'Black'}).since(readLooks({})), {'theme': 'light', 'dark': 'Black'});
  });

  test('names', () {
    expect(listed(['a', 'b', 'c']), '`a`, `b` and `c`');
    expect(onBoard('the node `node` has nodes'), 'The step `node` has steps');
    expect(uncoded(coded('a`b').substring(1, 4)), 'a`b');
  });

  group('the door', () {
    // The test kit answers every request with 400 unless this is taken away.
    setUp(() => HttpOverrides.global = null);

    test('sends the key and reads a stream', () async {
      final (door, server) = await core((request) async {
        expect(request.headers.value('Cakrawala-Key'), 'abc');
        expect(request.headers.value('Origin'), isNull);
        request.response.headers.set('Cakrawala-Proof', 'p1');
        request.response.write(': hello\n\nevent: tabs\ndata: {"tabs":[]}\n\nevent: state\ndata: {"name":"é"}\n\n');
        await request.response.close();
      });
      final signal = Signal();
      final news = await follow(door, [4], signal).take(3).toList();
      signal.abort();
      expect((news[0] as RowNews).row, {'tabs': <Object>[]});
      expect((news[1] as StateNews).state.name, 'é');
      expect(news[2], isA<LostNews>());
      await server.close(force: true);
    });

    test('it never goes through a proxy of the computer', () async {
      final (_, server) = await core((request) async => say(request, 1));
      final client = HttpClient()..findProxy = (_) => 'PROXY 127.0.0.1:9';
      final door = Door('http://127.0.0.1:${server.port}/#key=abc', client: client);
      expect(await door.get('/x'), 1);
      await server.close(force: true);
    });

    test('a no is a sentence', () async {
      final (door, server) = await core((request) async => say(request, {'error': 'no_key', 'message': 'open it again'}, status: 401, proof: null));
      await expectLater(door.get('/x'), throwsA(isA<Refusal>().having((no) => no.message, 'message', 'open it again')));
      await server.close(force: true);
    });

    test('another program at the address hears nothing more', () async {
      var asked = 0;
      final (door, server) = await core((request) async => say(request, 1, proof: 'p${++asked}'));
      expect(await door.get('/x'), 1);
      await expectLater(door.get('/x'), throwsA(isA<Refusal>().having((no) => no.error, 'error', 'stranger')));
      await expectLater(door.get('/x'), throwsA(isA<Refusal>()));
      expect(asked, 2);
      await server.close(force: true);
    });

    test('after it is closed, whoever listens or asks hears that the core has ended', () async {
      final (door, server) = await core((request) async {
        request.response
          ..bufferOutput = false
          ..headers.set('Cakrawala-Proof', 'p1')
          ..write('event: tabs\ndata: {"tabs":[]}\n\n');
        await request.response.flush();
      });
      final news = await follow(door, [4], Signal(), again: const Duration(milliseconds: 10)).map((one) {
        if (one is RowNews) door.close();
        return one;
      }).toList();
      expect((news.last as LostNews).why, 'Cakrawala has ended. Start it again.');
      await expectLater(door.get('/x'), throwsA(isA<Refusal>()));
      await server.close(force: true);
    });

    test('an answer that is on its way ends with its signal, also for the core', () async {
      final isGone = Completer<void>();
      final (door, server) = await core((request) async {
        request.response.headers.set('Cakrawala-Proof', 'p1');
        request.response.bufferOutput = false;
        final more = Stream.periodic(const Duration(milliseconds: 2), (_) => List.filled(1000, 65));
        await request.response.addStream(more).then<void>((_) {}, onError: (_) {});
        isGone.complete();
      });
      addTearDown(() => server.close(force: true));
      final signal = Signal();
      final (:isJson, :bytes) = await door.fetch('/x', signal: signal);
      expect(isJson, isFalse);
      var many = 0;
      await expectLater(bytes.forEach((piece) {
        if ((many += piece.length) > 5000) signal.abort();
      }).timeout(const Duration(seconds: 5)), throwsA(isA<Aborted>()));
      await isGone.future.timeout(const Duration(seconds: 5));
    });

    test('what nobody needs any more is dropped', () async {
      final (door, server) = await core((request) async {});
      final signal = Signal();
      final answer = door.get('/x', signal: signal);
      Future<void>.delayed(const Duration(milliseconds: 50), signal.abort);
      await expectLater(answer, throwsA(isA<Object>()));
      await server.close(force: true);
    });
  });

  testWidgets('a picture with the letters of the app', (tester) async {
    await show(tester, Builder(builder: (context) => Text('Cakrawala 123 é', style: Look.of(context).words(weight: Fonts.strong))), size: const Size(300, 80));
    await see(tester, 'letters');
    expect(find.text('Cakrawala 123 é'), findsOneWidget);
  });
}
