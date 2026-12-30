// What keys do to the text. The table of Enter comes from CodeMirror, which the page of the board used.

import 'package:cakrawala_app/editor/editor.dart';
import 'package:flutter_test/flutter_test.dart';

/// A text with `|` for the cursor, or `<` and `>` around what is chosen.
CodeLineEditingController code(String text, [String file = 'a.sql']) {
  final from = text.indexOf('<'), hasChoice = !text.contains('|'), to = hasChoice ? text.indexOf('>') - 1 : text.indexOf('|');
  final bare = text.replaceAll(RegExp(hasChoice ? '[<>]' : r'\|'), ''), all = CodeLineEditingController.fromText(bare, file: file);
  CodeLinePosition at(int offset) {
    final before = bare.substring(0, offset).split('\n');
    return CodeLinePosition(index: before.length - 1, offset: before.last.length);
  }

  return all..selection = CodeLineSelection(base: at(hasChoice ? from : to), extent: at(to));
}

/// The text in the same way.
String seen(CodeLineEditingController code) {
  final text = code.text, from = code.offsetOf(code.selection.start), to = code.offsetOf(code.selection.end);
  return from == to ? text.replaceRange(from, from, '|') : '${text.substring(0, from)}<${text.substring(from, to)}>${text.substring(to)}';
}

/// What is there after these keys.
String after(String text, List<String> commands, {String file = 'a.sql', bool isExtending = false}) {
  final all = code(text, file);
  for (final one in commands) {
    all.run(one, isExtending: isExtending, page: 10);
  }
  return seen(all);
}

/// Types letter by letter, as somebody does it.
void type(CodeLineEditingController code, String text) {
  for (final letter in text.split('')) {
    code
      ..replace(code.selection.start, code.selection.end, letter, kind: 'type')
      ..settleLine();
  }
}

const _enter = [
  ('py', "def f(x):|", "def f(x):\n    |"),
  ('py', "if a:\n    b\n    |", "if a:\n    b\n\n    |"),
  ('py', "x = [1,|", "x = [1,\n     |"),
  ('py', "x = [1, 2|]", "x = [1, 2\n    |]"),
  ('py', "f(a|)", "f(a\n |)"),
  ('py', "f(a,\n  b,|", "f(a,\n  b,\n  |"),
  ('py', "x = {|}", "x = {\n    |\n}"),
  ('py', "x = {\n    'a': 1|\n}", "x = {\n    'a': 1\n    |\n}"),
  ('py', "x = f(|\n    a)", "x = f(\n    |\n    a)"),
  ('py', "x = f(  # why|", "x = f(  # why\n    |"),
  ('py', "def f(a,\n      b):|", "def f(a,\n      b):\n    |"),
  ('py', "if a:\n    f(\n        b)|", "if a:\n    f(\n        b)\n    |"),
  ('py', "if a: b|", "if a: b\n|"),
  ('py', "class A: |", "class A: \n    |"),
  ('py', "async def f():|", "async def f():\n    |"),
  ('py', "try:|", "try:\n    |"),
  ('py', "x = 'a:|'", "x = 'a:\n|'"),
  ('py', "y = 1  # if x:|", "y = 1  # if x:\n|"),
  ('py', "s = \"\"\"a\n   b|\n\"\"\"", "s = \"\"\"a\n   b\n   |\n\"\"\""),
  ('py', "if x:\n    y = [\n        1,\n    ]|", "if x:\n    y = [\n        1,\n    ]\n    |"),
  ('py', "for a in f(|):", "for a in f(\n    |\n):"),
  ('py', "x = (a +|\nb)", "x = (a +\n     |\nb)"),
  ('py', "match a:|", "match a:\n    |"),
  ('py', "match a:\n    case 1:|", "match a:\n    case 1:\n        |"),
  ('py', "lambda x:|", "lambda x:\n|"),
  ('py', "d = {'a':|", "d = {'a':\n     |"),
  ('py', "@x|", "@x\n|"),
  ('py', "x = 1|\ny = 2", "x = 1\n|\ny = 2"),
  ('r', "f <- function(x) {|}", "f <- function(x) {\n  |\n}"),
  ('r', "f <- function(x) {\n  a|\n}", "f <- function(x) {\n  a\n  |\n}"),
  ('r', "a <- c(1,|", "a <- c(1,\n       |"),
  ('r', "a <- c(\n  1,|", "a <- c(\n  1,\n  |"),
  ('r', "if (a) {|", "if (a) {\n  |"),
  ('r', "if (a) {\n  b(c,|\n}", "if (a) {\n  b(c,\n    |\n}"),
  ('sql', "select a|", "select a\n|"),
  ('sql', "select a|\nfrom t", "select a\n  |\nfrom t"),
  ('sql', "select a\n|from t", "select a\n\n  |from t"),
  ('sql', "  select a\n  from t|\n  where b", "  select a\n  from t\n    |\n  where b"),
  ('sql', "select a from (select b|", "select a from (select b\n  |"),
  ('sql', "select a;|", "select a;\n|"),
  ('sql', "select a|;", "select a\n  |;"),
  ('sql', "with a as (|)", "with a as (\n  |\n)"),
  ('sql', "select a;\n  select b|\n from c", "select a;\n  select b\n    |\n from c"),
  ('sql', "select a\n  |", "select a\n\n|"),
  ('sql', "  |", "\n|"),
  ('sql', "|", "\n|"),
  ('sql', "-- a|", "-- a\n|"),
  ('sql', "select a -- b|", "select a -- b\n|"),
  ('sql', "select 'a\n  b|\nc'", "select 'a\n  b\n  |\nc'"),
  ('sql', "    select a\n    from t|", "    select a\n    from t\n|"),
  ('sql', "select a,|", "select a,\n|"),
  ('sql', "create table a (\n  b int,|\n);", "create table a (\n  b int,\n  |\n);"),
  ('sh', "  a|", "  a\n  |"),
  ('sh', "if x; then|", "if x; then\n|"),
  ('sh', "  |", "\n  |"),
  ('sh', "a {|}", "a {\n|\n}"),
  ('ps1', "  if (\$a) {|}", "  if (\$a) {\n  |\n  }"),
  ('ps1', "  a|", "  a\n  |"),
  ('py', '    x = 1|', '    x = 1\n    |'),
  ('txt', '  a|b', '  a\n  |b'),
];

void main() {
  test('Enter goes in and out', () {
    for (final (file, before, then) in _enter) {
      expect(after(before, ['new line'], file: 'a.$file'), then, reason: '$file: $before');
    }
  });

  test('an else goes where its if is, and a bracket where the line with the other one starts', () {
    final all = code('def f(a):\n    if a:\n        return 1\n        |', 'a.py');
    type(all, 'else:');
    expect(seen(all), 'def f(a):\n    if a:\n        return 1\n    else:|');
    all.undo();
    expect(all.text, endsWith('\n        '));
    final dict = code('x = {\n    "a": 1,\n    |', 'a.py');
    type(dict, '}');
    expect(seen(dict), 'x = {\n    "a": 1,\n}|');
    final word = code('if a:\n    x = "|', 'a.py');
    type(word, 'else:');
    expect(seen(word), 'if a:\n    x = "else:|');
  });

  test('the cursor goes by letters, words and lines', () {
    expect(after('a|😀b', ['right']), 'a😀|b');
    expect(after('ab\n|cd', ['left']), 'ab|\ncd');
    expect(after('select |total_eur, b', ['word right']), 'select total_eur|, b');
    expect(after('select total_eur, |b', ['word left']), 'select total_eur|, b');
    expect(after('  a b|', ['line start']), '  |a b');
    expect(after('  |a b', ['line start']), '|  a b');
    expect(after('long line|\na\nlong line', ['down', 'down']), 'long line\na\nlong line|');
    expect(after('a|b\ncd', ['down', 'down']), 'ab\ncd|');
    expect(after('ab\nc|d', ['up'], isExtending: true), 'a<b\nc>d');
    expect(after('a<bc>d', ['left']), 'a|bcd');
    expect(after('a<bc>d', ['right']), 'abc|d');
    expect(after('ab|\ncd', ['all']), '<ab\ncd>');
    expect(after('a\nb|\nc', ['line']), 'a\n<b\n>c');
  });

  test('keys delete letters, words and lines', () {
    expect(after('a😀|', ['delete left']), 'a|');
    expect(after('a\n|b', ['delete left']), 'a|b');
    expect(after('a|\nb', ['delete right']), 'a|b');
    expect(after('one two|', ['delete word left']), 'one |');
    expect(after('one| two', ['delete word right']), 'one|');
    expect(after('a\nb|b\ncc', ['delete lines']), 'a\nc|c');
    expect(after('a\nb|b', ['delete lines']), 'a|');
    expect(after('        |x', ['delete left'], file: 'a.py'), '    |x');
    expect(after('     |x', ['delete left'], file: 'a.py'), '    |x');
    expect(after('a    |x', ['delete left'], file: 'a.py'), 'a   |x');
  });

  test('lines go in, out, up and down, are copied, and become comments', () {
    expect(after('a|\nb', ['indent']), '  a|\nb');
    expect(after('<a\nb>', ['indent'], file: 'a.py'), '<    a\n    b>');
    expect(after('    a|', ['outdent']), '  a|');
    expect(after('\ta|', ['outdent']), '  a|');
    expect(after('a\nb|', ['lines up']), 'b|\na');
    expect(after('a|\nb', ['lines down']), 'b\na|');
    expect(after('a|\nb', ['copy lines down']), 'a\na|\nb');
    expect(after('a|\nb', ['copy lines up']), 'a|\na\nb');
    expect(after('  a|', ['comment']), '  -- a|');
    expect(after('  -- a|', ['comment']), '  a|');
    expect(after('<a\n\n  b>', ['comment'], file: 'a.py'), '<# a\n\n#   b>');
    expect(after('a|', ['comment'], file: 'a.txt'), 'a|');
  });

  test('a bracket knows the other one, but not in a text or a comment', () {
    expect(after('f|(a, ")", (b)) -- )', ['bracket']), 'f(a, ")", (b)|) -- )');
    expect(code('f(|a').brackets, isNull);
    expect(code('"("|').brackets, isNull);
    final (here, other) = code('(\n(a)\n)|').brackets!;
    expect('$here $other', '2:0 0:0');
  });

  test('undo takes back what was typed at once, and redo brings it again', () async {
    final all = code('a|');
    type(all, 'bcd');
    expect(all.text, 'abcd');
    all.run('new line');
    type(all, 'ef');
    all.undo();
    expect(seen(all), 'abcd\n|');
    all.undo();
    expect(seen(all), 'abcd|');
    all.undo();
    expect(seen(all), 'a|');
    all.undo();
    expect(seen(all), 'a|');
    for (int i = 0; i < 5; i++) {
      all.redo();
    }
    expect(seen(all), 'abcd\nef|');
    // Somewhere else it is another step.
    all.undo();
    type(all, 'x');
    all.run('up');
    type(all, 'y');
    all.undo();
    expect(all.text, 'abcd\nx');
  });

  test('a change from outside keeps the cursor and what can be taken back', () {
    final all = code('one\ntwo|\nthree');
    int edits = all.edits;
    type(all, '!');
    expect(all.edits, edits + 1);
    edits = all.edits;
    all
      ..meet('zero\none\ntwo!\nthree')
      ..meet('zero\none\ntwo!\nthree and');
    expect(seen(all), 'zero\none\ntwo!|\nthree and');
    expect(all.edits, edits);
    all.undo();
    expect(seen(all), 'zero\none\ntwo|\nthree and');
    all.redo();
    // It went over what was typed, so nobody can take that back any more.
    all.meet('zero\nTWO');
    all.undo();
    expect(all.text, 'zero\nTWO');
  });

  test('the ends of lines from Windows are ends of lines', () {
    final all = code('a\r\nb|');
    expect(all.lines.length, 2);
    all.insert('c\r\nd');
    expect(all.text, 'a\nbc\nd');
  });

  test('words and lines are chosen by clicks', () {
    CodeLineSelection word(String text) => code(text).wordAt(code(text).selection.extent);
    expect('${word('ab c|d_1 e')}', '0:3-0:7');
    expect('${word('ab|')}', '0:0-0:2');
    expect('${word('|')}', '0:0-0:0');
    expect('${code('a|\nb').lineAt(0)}', '0:0-1:0');
    expect('${code('a\nb|').lineAt(1)}', '1:0-1:1');
  });

  test('colours of a long text follow only what changed', () {
    final all = CodeLineEditingController.fromText([for (int i = 0; i < 5000; i++) 'select $i -- line'].join('\n'), file: 'a.sql')..colourTo(4999);
    final last = all.lines.last;
    all.insert('x');
    all.colourTo(4999);
    expect(identical(all.lines.last, last), isTrue);
    all.insert('/*');
    all.colourTo(4999);
    expect(all.lines.last.parts!.single.$2, 'comment');
    all.undo();
    all.colourTo(4999);
    expect(all.lines.last.parts!.first, ('select', 'word'));
  });
}
