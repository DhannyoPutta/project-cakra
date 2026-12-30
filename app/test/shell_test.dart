// What is typed in the terminal reaches the shell whole and in order, and what the shells say
// comes through one line.

import 'dart:async';
import 'dart:convert';

import 'package:cakrawala_app/core/door.dart';
import 'package:cakrawala_app/terminal/ears.dart';
import 'package:cakrawala_app/terminal/shell.dart';
import 'package:flutter/services.dart' show PhysicalKeyboardKey;
import 'package:flutter_test/flutter_test.dart';

import 'core_with_answers.dart';

void never(Object error) => fail('$error');

Said piece(int from, String text) => Said({'shell': 1, 'from': from, 'text': text, 'is_start': false, 'is_past': false, 'is_over': false});

/// Lines that say what the test wants.
class Lines {
  final all = <({List<Wanted> wanted, Signal signal, StreamController<Heard> said})>[];
  late final ears = Ears((wanted, signal) async {
    final said = StreamController<Heard>();
    all.add((wanted: wanted, signal: signal, said: said));
    return said.stream;
  });

  void say(int line, int at, Said said) => all[line].said.add((at: at, said: said));

  /// What wanted says, as text, because maps are not equal by what is in them.
  String wanted(int line) => [for (final (:at, :spot) in all[line].wanted) '$at ${jsonEncode(spot)}'].join(', ');

  ({List<String> heard, Signal stop, Future<String?> over}) listen(int at, {Future<void> Function()? busy}) {
    final heard = <String>[], stop = Signal();
    Future<String?> hear() async {
      try {
        await for (final said in ears.hear(at, null, stop)) {
          heard.add(Said(said).text);
          await busy?.call();
        }
        return null;
      } on Object catch (error) {
        return wordsOf(error);
      }
    }

    return (heard: heard, stop: stop, over: hear());
  }
}

void main() {
  test('while one part is on its way, the rest waits and goes together', () async {
    final sent = <String>[], doors = <Completer<void>>[];
    final typist = Typist((text) {
      sent.add(text);
      doors.add(Completer());
      return doors.last.future;
    }, never);
    final all = typist.type('l');
    unawaited(typist.type('s'));
    unawaited(typist.type('\r'));
    expect(sent, ['l']);
    doors[0].complete();
    await soon();
    expect(sent, ['l', 's\r']);
    doors[1].complete();
    await all;
    expect(sent.length, 2);
  });

  test('a long text goes in parts, and none ends inside of a sign', () async {
    final sent = <String>[], text = 'x${'😀' * mostTyped}';
    await Typist((text) async => sent.add(text), never).type(text);
    expect(sent.length, greaterThan(1));
    expect(sent.join() == text, isTrue);
    for (final part in sent) {
      expect(part.length, lessThanOrEqualTo(mostTyped));
      expect(part.runes.every((letter) => letter < 0xd800 || letter > 0xdfff), isTrue);
    }
  });

  test('after a mistake, nothing of the rest is sent', () async {
    final sent = <String>[], problems = <String>[];
    var isBroken = true;
    final typist = Typist((text) async {
      sent.add(text);
      if (isBroken) throw const Refusal('trouble', 'no');
    }, (error) => problems.add(wordsOf(error)));
    final first = typist.type('rm ');
    unawaited(typist.type('-r x'));
    await first;
    expect((sent.join('|'), problems.join('|')), ('rm ', 'no'));
    isBroken = false;
    await typist.type('ls');
    expect(sent, ['rm ', 'ls']);
  });

  test('each character is one byte', () => expect(utf8.decode(bytesOf('\u00c3\u00a9')), 'é'));

  test('Ctrl-C and Ctrl-V copy and paste, but not on a Mac, and with every keyboard', () {
    const c = PhysicalKeyboardKey.keyC, v = PhysicalKeyboardKey.keyV;
    String? press(String label, PhysicalKeyboardKey key, {bool isMac = false}) => handOf(label, key, hasControl: true, isMac: isMac);
    expect(press('C', c), 'copy');
    expect(press('v', v), 'paste');
    expect(press('C', c, isMac: true), null);
    expect(press('V', v, isMac: true), null);
    // Dvorak has a J on the key of the C, and its C on that of the I.
    expect(press('J', c), null);
    expect(press('C', PhysicalKeyboardKey.keyI), 'copy');
    expect(press('с', c), 'copy', reason: 'a letter of Russian');
    expect(handOf('C', c, hasControl: true, hasShift: true, isMac: false), null);
    expect(handOf('C', c, hasControl: false, isMac: false), null);
  });

  test('answers of the terminal are told from keys', () {
    for (final answer in [
      '\x1b[24;80R', '\x1b[?24;80R', '\x1b[?1;2c', '\x1b[>0;276;0c', '\x1b[0n', '\x1b[?2004;1\$y', '\x1b]10;rgb:aaaa/bbbb/cccc\x07', '\x1bP1\$r0m\x1b\\', '\x1b[?0u',
    ]) {
      expect(isAnswer(answer), isTrue, reason: jsonEncode(answer));
    }
    for (final keys in [
      'e', 'é', '\r', '\x03', '\x1b', '\x1b[A', '\x1bOP', '\x1b[1;5C', '\x1b[3~', '\x1bb', '\x1b[200~pasted\x1b[201~', '\x1b[<0;10;5M', '\x1b[I',
    ]) {
      expect(isAnswer(keys), isFalse, reason: jsonEncode(keys));
    }
  });

  test('all terminals share one line, and nothing is lost or comes twice', () async {
    final lines = Lines(), one = lines.listen(1);
    await soon();
    lines.say(0, 1, piece(3, 'abc'));
    await soon();
    final two = lines.listen(2);
    await soon();
    expect(lines.all[0].signal.isOver, isTrue);
    expect(lines.wanted(1), '1 {"shell":1,"from":3}, 2 null');
    // The old line still had something, which the new one says too.
    lines.say(0, 1, piece(4, 'd'));
    lines.say(1, 1, piece(4, 'd'));
    lines.say(1, 2, piece(1, 'x'));
    await soon();
    expect((one.heard.join('|'), two.heard.join('|')), ('abc|d', 'x'));

    one.stop.abort();
    expect(await one.over, null);
    await soon();
    expect(lines.wanted(2), '2 {"shell":1,"from":1}');
    two.stop.abort();
    expect(await two.over, null);
    expect([for (final line in lines.all) line.signal.isOver], [true, true, true]);
  });

  test('when the line breaks, every terminal hears of it and can come again', () async {
    final lines = Lines(), one = lines.listen(1), two = lines.listen(2);
    await soon();
    lines.all.last.said.addError(const Refusal('trouble', 'gone'));
    expect([await one.over, await two.over], ['gone', 'gone']);
    final again = lines.listen(1);
    await soon();
    unawaited(lines.all.last.said.close());
    expect(await again.over, null);
    expect(lines.all.length, 3);
  });

  test('the next piece waits until the one before it is on the screen', () async {
    final doors = <Completer<void>>[], lines = Lines();
    final one = lines.listen(1, busy: () => (doors..add(Completer())).last.future);
    await soon();
    lines.say(0, 1, piece(1, 'a'));
    lines.say(0, 1, piece(2, 'b'));
    await soon();
    expect(one.heard, ['a']);
    // Another terminal goes on from what was heard, and not from what waits.
    final two = lines.listen(2);
    await soon();
    expect(lines.wanted(1), '1 {"shell":1,"from":1}, 2 null');
    doors.first.complete();
    lines.say(1, 1, piece(2, 'b'));
    await soon();
    await soon();
    expect(one.heard, ['a', 'b']);
    doors.last.complete();
    one.stop.abort();
    two.stop.abort();
    expect(await one.over, null);
  });

  test('the core is asked for both projects with what was heard', () async {
    final asked = <String>[];
    final ears = Ears.of(_Lines((path) {
      asked.add(path);
      return Stream.fromIterable([(name: 'said', data: jsonEncode(piece(9, 'x'))), (name: 'said beside', data: jsonEncode(piece(5, 'y')))]);
    }));
    final stop = Signal(), one = ears.hear(4, {'shell': 1, 'from': 8}, stop).toList(), two = ears.hear(7, null, stop).toList();
    expect([for (final said in await one) said['text']], ['x']);
    expect([for (final said in await two) said['text']], ['y']);
    expect(asked.last, '/api/at/4/terminal?shell=1&from=8&beside=7');
  });
}

class _Lines extends MadeUp {
  _Lines(this.open);
  final Stream<Event> Function(String path) open;

  @override
  Future<Stream<Event>> line(String path, {Signal? signal}) async => open(path);
}
