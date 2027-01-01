@TestOn('linux || mac-os')
library;

import 'dart:io';

import 'package:cakrawala_app/core/door.dart';
import 'package:cakrawala_app/core/launch.dart';
import 'package:flutter_test/flutter_test.dart';

/// A made-up core that says this.
String fake(String script) {
  final folder = Directory.systemTemp.createTempSync('core');
  addTearDown(() => folder.deleteSync(recursive: true));
  final file = File('${folder.path}/core')..writeAsStringSync('#!/bin/sh\n$script\n');
  Process.runSync('chmod', ['+x', file.path]);
  return file.path;
}

void main() {
  test('the core tells its address, hears what to open, and ends with its input', () async {
    final core = await Core.start(from: fake('[ "\$*" = "board --launcher --terminal /a b" ] && echo \'{"door":1,"address":"http://127.0.0.1:1","key":"abc"}\'; cat; exit 7'), folder: '/a b', hasTerminal: true);
    await core.stop();
    expect(await core.end, 7);
  });

  test('the settings go through its input, and each answer to its question', () async {
    final core = await Core.start(from: fake(r'''echo '{"door":1,"address":"http://127.0.0.1:1","key":"abc"}'
read one; read two
echo '{"id":2,"problem":"`time` must be more than 0"}'; echo 'hello'
case "$one" in '{"id":1,"settings":{"time":null}}') echo '{"id":1,"settings":{"ask_from":"heavy"}}';; esac
read three; exit 3'''));
    final first = core.settings({'time': null}), second = core.settings({'time': '0 h'});
    await expectLater(second, throwsA(isA<Refusal>().having((no) => no.message, 'message', '`time` must be more than 0')));
    expect(await first, {'ask_from': 'heavy'});
    // One that ends keeps nobody waiting.
    await expectLater(core.settings(const {}), throwsA(isA<Refusal>().having((no) => no.error, 'error', 'trouble')));
    expect(await core.end, 3);
    await expectLater(core.settings(const {}), throwsA(isA<Refusal>()));
  });

  test('new projects go through its input too', () async {
    final core = await Core.start(from: fake(r'''echo '{"door":1,"address":"http://127.0.0.1:1","key":"abc"}'
read one; read two; read three; read four; read five
[ "$one" = '{"id":1,"place":{"data":"/a/Sales 2027.csv"}}' ] && echo '{"id":1,"place":{"name":"Sales 2027","folder":"/you/Sales-2027"}}'
[ "$two" = '{"id":2,"place":{"name":"b","around":"/c"}}' ] && echo '{"id":2,"problem":"no"}'
[ "$three" = '{"id":3,"new":{"name":"b","folder":"/b","data":"/a/c.csv"}}' ] && echo '{"id":3,"project":{"at":4,"name":"b","folder":"/b","step":"c","left_out":2}}'
[ "$four" = '{"id":4,"cancel":3}' ] && echo '{"id":4,"cancelled":3}'
[ "$five" = '{"id":5,"example":{"name":"cafe"}}' ] && echo '{"id":5,"project":{"at":5,"name":"cafe","folder":"/cafe","step":null,"left_out":0}}'
cat'''));
    final place = core.place(data: '/a/Sales 2027.csv'), wrong = core.place(name: 'b', around: '/c');
    core.cancel();
    final made = core.make(name: 'b', folder: '/b', data: '/a/c.csv');
    core.cancel();
    final example = core.example('cafe');
    await expectLater(wrong, throwsA(isA<Refusal>().having((no) => no.message, 'message', 'no')));
    expect(await place, (name: 'Sales 2027', folder: '/you/Sales-2027'));
    expect(await made, (at: 4, name: 'b', folder: '/b', step: 'c', leftOut: 2));
    expect(await example, (at: 5, name: 'cafe', folder: '/cafe', step: null, leftOut: 0));
    await core.stop();
  });

  test('without a core next to the app, nothing else is started', () {
    expect(program, throwsA(isA<Refusal>().having((no) => no.error, 'error', 'no_core')));
  });

  test('why there is no core is said in its words', () async {
    Future<Object> said(String script) async {
      try {
        await Core.start(from: fake(script));
      } on Object catch (error) {
        return error;
      }
      return 'it started';
    }

    expect('${await said('echo \'{"door":1,"problem":"no project here"}\'')}', 'no project here');
    expect(await said('echo \'{"door":1,"opened":"cafe is a tab"}\''), isA<Elsewhere>());
    for (final other in ['echo \'{"door":2,"address":"http://127.0.0.1:1","key":"abc"}\'', 'echo hello', 'exit 1']) {
      expect(await said(other), isA<Refusal>().having((no) => no.error, 'error', 'other_core'));
    }
    expect(() => Core.start(from: '/nowhere/core'), throwsA(isA<Refusal>().having((no) => no.error, 'error', 'no_core')));
  });
}
