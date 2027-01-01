// A log in the middle of the board. The core is made up, and does what the real one says it does.

import 'dart:math';

import 'package:cakrawala_app/closer/lines/lines_lens.dart';
import 'package:cakrawala_app/closer/lines/lines_view.dart';
import 'package:cakrawala_app/core/door.dart';
import 'package:flutter/gestures.dart';
import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart' show TextPainter, TextSpan, debugPrint;
import 'package:flutter_test/flutter_test.dart';

import '../see.dart';
import '../whole.dart';
import 'one_file.dart';

typedef _One = ({int at, String text, String? level, String kind});

/// A log of a night, with errors near its end.
final _log = () {
  final chance = Random(4), all = <_One>[];
  var at = 0;
  for (var i = 0; i < 5000; i++) {
    final time = '04:${(i ~/ 100).toString().padLeft(2, '0')}:${(i % 60).toString().padLeft(2, '0')}', isBad = i > 4100 && i < 4180 && i.isEven, isSlow = chance.nextInt(20) == 0;
    final (level, words, kind) = isBad ? ('error', 'ERROR db: no answer from table orders after ${chance.nextInt(900)} ms', 'ERROR db: no answer from table orders after # ms')
        : isSlow ? ('warning', 'WARN db: slow query, ${chance.nextInt(900)} ms', 'WARN db: slow query, # ms')
        : ('info', 'INFO web: GET /orders/${chance.nextInt(9000)} 200 in ${chance.nextInt(90)} ms', 'INFO web: GET /orders/# # in # ms');
    all.add((at: at, text: '$time $words', level: level, kind: '#:#:# $kind'));
    at += all.last.text.length + 1;
  }
  return all;
}();
final _bytes = _log.last.at + _log.last.text.length + 1;

/// What `lines.rs` does.
class _Core {
  bool isCounted = false, isLarge = false;
  final asked = <Json>[];

  Json call(Json ask, bool knows) {
    asked.add(ask);
    final only = (ask['only'] ?? const <String, dynamic>{}) as Json, isAll = only.isEmpty;
    if (isLarge && !knows && (!isAll || ask['is'] == 'sum')) return {'asks': {'grade': 'heavy', 'words': 'heavy', 'work': 'reads 1.2 GB'}};
    bool has(_One one) => (only['level'] == null || one.level == only['level']) && (only['kind'] == null || one.kind == only['kind']);
    Json line(_One one) => {'at': one.at, 'text': one.text, 'is_cut': false, 'level': one.level, 'kind': one.kind, 'number': isCounted ? _log.indexOf(one) + 1 : null};
    switch (ask['is']) {
      case 'from':
        final from = _log.lastWhere((one) => one.at <= (ask['from'] as int)).at, found = _log.where((one) => one.at >= from && has(one)).take(ask['most']).toList();
        if ((ask['from'] as int) >= _bytes) return {'lines': <Json>[], 'from': _bytes, 'to': _bytes, 'all': _bytes};
        final last = found.length < (ask['most'] as int) ? _bytes : found.last.at + found.last.text.length + 1;
        return {'lines': [for (final one in found) line(one)], 'from': from, 'to': last, 'all': _bytes};
      case 'before':
        final before = _log.where((one) => one.at < (ask['before'] as int) && has(one)).toList(), found = before.sublist(max(0, before.length - (ask['most'] as int)));
        return {'lines': [for (final one in found) line(one)], 'from': found.length < (ask['most'] as int) ? 0 : found.first.at, 'to': ask['before'], 'all': _bytes};
      case 'find':
        bool fits(_One one) => has(one) && one.text.toLowerCase().contains((ask['words'] as String).toLowerCase());
        final from = ask['from'] as int;
        return {'at': (ask['back'] == true ? _log.where((one) => one.at < from && fits(one)).lastOrNull : _log.where((one) => one.at >= from && fits(one)).firstOrNull)?.at};
    }
    isCounted = true;
    Json levels(Iterable<_One> some) => {for (final level in const ['error', 'warning', 'info', 'debug']) level: some.where((one) => one.level == level).length, 'none': 0};
    final kinds = <String, int>{};
    for (final one in _log) {
      kinds[one.kind] = (kinds[one.kind] ?? 0) + 1;
    }
    return {
      'lines': _log.length, 'levels': levels(_log), 'has_more_kinds': false,
      'places': [for (var i = 0; i < 240; i++) levels(_log.where((one) => one.at * 240 ~/ _bytes == i))],
      'kinds': [for (final MapEntry(:key, :value) in kinds.entries.toList()..sort((a, b) => b.value - a.value)) {'text': key, 'count': value, 'first': 0}],
    };
  }
}

Future<(OneBoard, LinesLens)> _open(WidgetTester tester, _Core core, {String theme = 'dark'}) async {
  final board = await lookingAt(tester, about: {'kind': 'lines', 'words': 'text', 'shape': 'lines', 'bytes': _bytes}, part: core.call, theme: theme);
  return (board, lensAt<LinesLens>(tester));
}

void main() {
  for (final theme in ['dark', 'light']) {
    testWidgets('a log shows its lines, how bad they are and what repeats ($theme)', (tester) async {
      final (board, lens) = await _open(tester, _Core(), theme: theme);
      await see(tester, 'log-$theme');
      final words = allWords(tester);
      for (final said in ['5,000 lines', 'Errors', 'Warnings', 'What repeats', 'You see line 1 to', '39 errors']) {
        expect(words, contains(said));
      }
      lens.find = 'orders';
      await tester.sendKeyEvent(LogicalKeyboardKey.keyN, character: 'n');
      await settle(tester);
      expect(lens.line!.text, contains('/orders/'));
      lens.find = '';
      await tester.sendKeyEvent(LogicalKeyboardKey.keyN, character: 'n');
      await settle(tester);
      expect(lens.line!.level, 'error');
      expect(lens.isPickedSeen, true);
      expect(allWords(tester), isNot(contains('out of view')));
      await see(tester, 'log-error-$theme');
      await board.close();
    });
  }

  testWidgets('the wheel goes on for as long as there are lines, and stops at the end', (tester) async {
    final (board, lens) = await _open(tester, _Core());
    final at = tester.getCenter(find.byType(LinesView));
    final mouse = TestPointer(1, PointerDeviceKind.mouse)..hover(at);
    for (var i = 0; i < 40; i++) {
      await tester.sendEventToBinding(mouse.scroll(const Offset(0, 400)));
      await settle(tester);
    }
    final first = lens.rows.firstWhere((one) => one.at >= lens.span.from);
    expect(first.number, 1 + 40 * 400 ~/ 20, reason: 'each line is 20 high, and none is lost on the way');
    await tester.keyOf(LogicalKeyboardKey.end);
    await settle(tester);
    expect(lens.span.to, _bytes);
    await tester.sendEventToBinding(mouse.scroll(const Offset(0, 4000)));
    await settle(tester);
    expect(lens.span.to, _bytes);
    await tester.sendEventToBinding(mouse.scroll(const Offset(0, -30000)));
    for (var i = 0; i < 20; i++) {
      await tester.sendEventToBinding(mouse.scroll(const Offset(0, -4000)));
      await settle(tester);
    }
    expect(lens.rows[lens.top].number, lessThan(3000));
    await tester.keyOf(LogicalKeyboardKey.home);
    await settle(tester);
    expect((lens.span.from, lens.top), (0, 0));
    await board.close();
  });

  testWidgets('only the errors show, and the picked one leads back to what is around it', (tester) async {
    final (board, lens) = await _open(tester, _Core());
    await tester.hitWords('Errors');
    await settle(tester);
    expect((lens.rows.length, lens.rows.every((one) => one.level == 'error')), (39, true));
    expect(allWords(tester), contains('39 of 5,000 lines'));
    await tester.tapAt(tester.getTopLeft(find.byType(LinesView)) + const Offset(200, 25), kind: PointerDeviceKind.mouse);
    await settle(tester);
    final picked = lens.line!;
    expect(picked.level, 'error');
    await tester.hitWords('Show what is around it');
    await settle(tester);
    expect((lens.isAll, lens.line!.at, lens.isPickedSeen), (true, picked.at, true));
    await tester.hitWords('Only lines like it');
    await settle(tester);
    expect(lens.rows.every((one) => one.kind == picked.kind), true);
    await board.close();
  });

  testWidgets('a very large file shows its lines at once, and asks before it counts them', (tester) async {
    final (board, lens) = await _open(tester, _Core()..isLarge = true);
    expect(lens.rows, isNotEmpty);
    expect(allWords(tester), contains('That reads all of it: Heavy'));
    expect(lens.sum, isNull);
    await see(tester, 'log-large');
    await tester.hitWords('Count them');
    await settle(tester);
    expect(lens.sum!.lines, 5000);
    expect(lens.rows.first.number, isNotNull);
    await board.close();
  });

  testWidgets('the strip below goes to another place', (tester) async {
    final (board, lens) = await _open(tester, _Core());
    lens.span.show(_bytes / 2, _bytes / 2 + 1000);
    await settle(tester);
    expect(lens.span.from, closeTo(_bytes / 2, 100));
    expect(lens.rows[lens.top].number, closeTo(2500, 60));
    await board.close();
  });

  testWidgets('a screen of lines takes as long as what shows, and not as the file', (tester) async {
    final (board, lens) = await _open(tester, _Core());
    final all = <int>[], letters = <int>[];
    for (var i = 0; i < 60; i++) {
      lens.scrollBy(33);
      final watch = Stopwatch()..start();
      await tester.pump();
      all.add(watch.elapsedMicroseconds);
      // A computer that is busy is slow with both.
      watch.reset();
      for (var line = 0; line < 30; line++) {
        TextPainter(textDirection: TextDirection.ltr, text: TextSpan(text: '2026-12-31 04:00:01 INFO line $i $line of a log'))
          ..layout()
          ..dispose();
      }
      letters.add(watch.elapsedMicroseconds);
    }
    final each = (all..sort())[30] / 1000, least = (letters..sort())[30] / 1000;
    debugPrint('a screen of lines: ${each.toStringAsFixed(2)} ms, only the letters: ${least.toStringAsFixed(2)} ms');
    expect(each, lessThan(40 * least + 4));
    await board.close();
  });
}
