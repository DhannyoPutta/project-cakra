import 'package:cakrawala_app/editor/editor.dart';
import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';
import 'package:flutter_test/flutter_test.dart';

import '../see.dart';

/// What each part of the code is, such as `word:select`. Spaces alone and plain names are left out.
String seen(String file, String code) => [
  for (final line in Language.of(file)!.colour(code.split('\n')))
    [for (final (text, kind) in line) if (kind != null) '$kind:$text'].join(' '),
].join(' | ');

/// Tells the program what an input program put together so far, as the system does it.
Future<void> say(WidgetTester tester, int client, List<Map<String, Object>> deltas) async {
  final message = SystemChannels.textInput.codec.encodeMethodCall(MethodCall('TextInputClient.updateEditingStateWithDeltas', [client, {'deltas': deltas}]));
  await tester.binding.defaultBinaryMessenger.handlePlatformMessage('flutter/textinput', message, (_) {});
  await tester.pump();
}

Map<String, Object> delta(String old, String text, int from, int to, {bool isDone = false}) {
  final all = old.replaceRange(from, to, text), end = from + text.length;
  return {
    'oldText': old, 'deltaText': text, 'deltaStart': from, 'deltaEnd': to, 'selectionBase': end, 'selectionExtent': end,
    'selectionAffinity': 'TextAffinity.downstream', 'selectionIsDirectional': false,
    'composingBase': isDone ? -1 : from, 'composingExtent': isDone ? -1 : end, if (all.isEmpty) 'empty': true,
  };
}

void main() {
  test('sql', () {
    expect(seen('a.sql', "SELECT n, 'it''s' FROM \"from\" -- end\nWHERE a1 > 12.5 /* a\nb */ and x"),
        "word:SELECT text:'it''s' word:FROM text:\"from\" comment:-- end | word:WHERE number:12.5 comment:/* a | comment:b */ word:and");
    expect(seen('a.sql', "select 'two\nlines' as x"), "word:select text:'two | text:lines' word:as");
    expect(seen('a.sql', 'select count(*), SUM (a), sum, mine(b)'), 'word:select word:count word:SUM', reason: 'a column can have the name of a function');
  });
  test('sql has all words of duckdb that no column can be called', () {
    // Those of `duckdb_keywords()` in DuckDB 2.0.1 that are only `reserved` or `type_function`, without true, false and null.
    const kept = 'all analyse analyze and anti any array as asc asof asymmetric at authorization binary both by case cast check collate collation column concurrently constraint create '
        'cross default deferrable desc describe distinct do else end except fetch for foreign freeze from full glob group having ilike in initially inner intersect into is '
        'isnull join lambda lateral leading left like limit natural not notnull offset on only or order outer overlaps pivot pivot_longer pivot_wider placing positional '
        'primary qualify references returning right select semi show similar some summarize symmetric table tablesample then to trailing union unique unpack unpivot using '
        'variadic verbose when where window with';
    expect([for (final word in kept.split(' ')) if (seen('a.sql', word) != 'word:$word') word], isEmpty);
    expect(seen('a.sql', 'begin; merge into t; copy t to; attach; rollup; current_date; escape'),
        'word:begin word:merge word:into word:copy word:to word:attach word:rollup word:current_date word:escape');
    expect(seen('a.sql', 'day, name, type, value, year, status, corr, position'), '', reason: 'these are columns more often');
    expect(seen('a.sql', 'corr(a, b), stddev_samp(a), percent_rank()'), 'word:corr word:stddev_samp word:percent_rank');
  });
  test('python', () {
    expect(seen('a.py', 'def f(x):  # why\n    return f"a \\" # b" + \'c\' * 0x1F'), "word:def comment:# why | word:return text:f\"a \\\" # b\" text:'c' number:0x1F");
    expect(seen('a.py', '"""one\ntwo""" if None\n""" x """ + y1'), 'text:"""one | text:two""" word:if number:None | text:""" x """');
  });
  test('shell and r', () {
    expect(seen('a.sh', 'if [ "\$a" = \'b\' ]; then # yes\n  echo a#b 3\nfi'), "word:if text:\"\$a\" text:'b' word:then comment:# yes | word:echo number:3 | word:fi");
    expect(seen('a.r', 'f <- function(x) x + 1 # one'), 'word:function number:1 comment:# one');
  });
  test('every line keeps its text', () {
    const code = "select 'a\n\n  b' , \"x -- 'é 漢字 😀\n/* \n*/ 1.2.3 ''' \\";
    for (final file in ['a.sql', 'a.py', 'a.sh', 'a.r']) {
      final lines = Language.of(file)!.colour(code.split('\n'));
      expect(lines.map((line) => line.map((part) => part.$1).join()).join('\n'), code, reason: file);
    }
  });

  testWidgets('the editor takes japanese that is put together step by step', (tester) async {
    final code = CodeLineEditingController.fromText('ab');
    int client = 0;
    tester.binding.defaultBinaryMessenger.setMockMethodCallHandler(SystemChannels.textInput, (call) async {
      if (call.method == 'TextInput.setClient') client = (call.arguments as List).first as int;
      return null;
    });
    await show(tester, CodeEditor(controller: code, autofocus: true));
    code.selection = CodeLineSelection.collapsed(index: 0, offset: 1);
    await tester.pump();
    await say(tester, client, [delta('ab', 'n', 1, 1)]);
    await say(tester, client, [delta('anb', 'に', 1, 2)]);
    await say(tester, client, [delta('aにb', 'にほん', 1, 2)]);
    await say(tester, client, [delta('aにほんb', '日本', 1, 4, isDone: true)]);
    expect(code.text, 'a日本b');
    await say(tester, client, [delta('a日本b', '語', 3, 3, isDone: true)]);
    expect(code.text, 'a日本語b');
    code.undo();
    await tester.pump();
    expect(code.text.contains('n') || code.text.contains('に'), isFalse, reason: 'nothing half done comes back: ${code.text}');
    await tester.pumpWidget(const SizedBox());
    await tester.pump(const Duration(seconds: 1));
  });

  testWidgets('what is put together keeps its cursor, wherever the input program has it', (tester) async {
    final code = CodeLineEditingController.fromText(''), told = <Object?>[];
    int client = 0;
    tester.binding.defaultBinaryMessenger.setMockMethodCallHandler(SystemChannels.textInput, (call) async {
      if (call.method == 'TextInput.setClient') client = (call.arguments as List).first as int;
      if (call.method == 'TextInput.setEditingState') told.add(call.arguments);
      return null;
    });
    await show(tester, CodeEditor(controller: code, autofocus: true));
    told.clear();
    // Fcitx has it before the letters. On Linux, Flutter forgets that something is put together as soon as
    // it hears something else from here.
    Map<String, Object> before(Map<String, Object> delta) => {...delta, 'selectionBase': 0, 'selectionExtent': 0};
    await say(tester, client, [before(delta('', 'n', 0, 0))]);
    await say(tester, client, [before(delta('n', 'ni', 0, 1))]);
    expect(told, isEmpty);
    expect((code.selection.extent.offset, code.composing), (0, const TextRange(start: 0, end: 2)));
    await say(tester, client, [delta('ni', '你', 0, 2, isDone: true)]);
    expect(told, isEmpty);
    expect((code.text, code.selection.extent.offset), ('你', 1));
    await tester.pumpWidget(const SizedBox());
    await tester.pump(const Duration(seconds: 1));
  });
}
