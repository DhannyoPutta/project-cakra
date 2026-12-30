import 'dart:convert';
import 'dart:io';

import 'package:cakrawala_app/story/draw.dart';
import 'package:cakrawala_app/story/on_board.dart';
import 'package:cakrawala_app/story/read.dart';
import 'package:cakrawala_app/story/write.dart' as write;
import 'package:flutter_test/flutter_test.dart';

import 'cafe.dart';

String kind(Piece piece) => switch (piece) {
  Heading() => 'heading',
  Item() => 'item',
  Quote() => 'quote',
  Rule() => 'rule',
  CodeBlock() => 'code block',
  Marked(:final look) => look,
  Linked() => 'link',
  Backslash() => 'backslash',
  Inset(:final kind) => kind,
};

/// Each piece with its letters.
List<String> seen(String text) => [for (final piece in read(text)) '${kind(piece)}: ${text.substring(piece.from, piece.to)}'];
List<T> only<T extends Piece>(String text) => read(text).whereType<T>().toList();
List<String> kinds(String text) => [for (final piece in read(text)) kind(piece)];

bool known(String name) => name.startsWith('forecast');
Drawing drawn(String text, [Range? chosen]) => draw(read(text), chosen, known);

/// What one sees, with `<...>` for what the app puts in.
String shown(String text, [Range? chosen]) => [
  for (final block in blocksOf(text, drawn(text, chosen)))
    [
      for (final part in block.parts)
        switch (part) { WordsPart(:final text) => text, SignPart(:final sign) => sign, InsetPart(:final key) => '<$key>' },
    ].join(),
].join('\n');
Range at(int from, [int? to]) => (from: from, to: to ?? from);

/// Applies a change, with `|` around what is chosen before and after.
String? doing(write.Edit? Function(String text, Range chosen) how, String marked) {
  final from = marked.indexOf('|'), last = marked.lastIndexOf('|'), text = marked.replaceAll('|', '');
  final edit = how(text, at(from, last == from ? from : last - 1));
  if (edit == null) return null;
  final now = write.withEdit(text, edit), chosen = edit.chosen, end = chosen.from == chosen.to ? '' : '|';
  return '${now.substring(0, chosen.from)}|${now.substring(chosen.from, chosen.to)}$end${now.substring(chosen.to)}';
}

void main() {
  test('the engine finds the same values', () {
    final cases = (jsonDecode(File('../crates/engine/tests/stories.json').readAsStringSync()) as List).cast<Map<String, dynamic>>();
    expect(cases.length, greaterThan(10));
    for (final {'text': String text, 'renamed': String renamed} in cases) {
      var now = text;
      for (final ValueInset(:from, :name) in only<ValueInset>(text).reversed) {
        if (name.split('.')[0] == 'forecast') now = now.replaceRange(from + 1, from + 1 + 'forecast'.length, 'plan');
      }
      expect(now, renamed);
    }
  });

  test('the example that was agreed on', () {
    final text = [
      '# Why the average of the weekday', '', 'Saturdays and Sundays sell far more.', 'So every coming day gets **the same weekday** so far:', '',
      r'$$f_d = \frac{1}{n} \sum_{i=1}^{n} c_{d-7i}$$', '', 'The busiest day will be {forecast.busiest}.', '',
      '```card', 'across = "date"', 'draw = [', '  { line = "cups", from = "daily" },', ']', '```',
    ].join('\n');
    expect(kinds(text), ['heading', 'bold', 'equation', 'value', 'card']);
    final equation = only<EquationInset>(text).single;
    expect((equation.text, equation.isBlock), (r'f_d = \frac{1}{n} \sum_{i=1}^{n} c_{d-7i}', true));
    expect(only<CardInset>(text).single.text, 'across = "date"\ndraw = [\n  { line = "cups", from = "daily" },\n]\n');
  });

  test('lines say what they are', () {
    expect(seen('## A *b*\n#no\n> q\n- one\n  12) two\n---\n-no'), [
      'heading: ## A *b*', 'italic: *b*', 'quote: > q', 'item: - one', 'item:   12) two', 'rule: ---',
    ]);
    final [one, two] = only<Item>('- one\n  12) two');
    expect((one.number, two.number, two.mark), (null, '12)', at(8, 11)));
  });

  test('bold and slanted words can be in each other', () {
    expect(seen('***a***'), ['bold: ***a***', 'italic: *a*']);
    expect(seen('**a *b* c**'), ['bold: **a *b* c**', 'italic: *b*']);
    expect(seen('*a **b***'), ['italic: *a **b***', 'bold: **b**']);
    for (final text in ['a_long_name', '2 * 3 * 4', '**', '** a **', '*a', 'a* b*', '* a', r'\*a\*']) {
      expect(only<Marked>(text), isEmpty, reason: text);
    }
    expect(seen('_a_ __b__'), ['italic: _a_', 'bold: __b__']);
  });

  test('addresses are links, and pictures say where they are', () {
    final links = only<Linked>('[the *docs*](https://a.example/x) and https://b.example/y.');
    expect([for (final link in links) link.address], ['https://a.example/x', 'https://b.example/y']);
    expect(seen('[a](b'), isEmpty);
    final picture = only<PictureInset>('![A cup](pictures/a.png)').single;
    expect((picture.from, picture.to, picture.words, picture.address), (0, 24, 'A cup', 'pictures/a.png'));
  });

  test('money is no equation, and what has no end stays a text', () {
    expect(only<EquationInset>(r'$5 and $6'), isEmpty);
    expect([for (final equation in only<EquationInset>(r'$x$, $ x$, $a\$')) equation.text], ['x']);
    expect(kinds('```card\nvalue = 1'), ['code block']);
    expect(kinds('\$\$\nx'), ['code block']);
    final empty = only<CardInset>('```card\n```').single;
    expect((empty.text, empty.inner), ('', at(8)));
  });

  test('a long story is read in a moment', () {
    final text = r'The *busiest* day of **{forecast.busiest}** has $x_1$ [cups](https://a.example) `a` \* _ * ** [' '\n' * 2600;
    final watch = Stopwatch()..start();
    expect(read(text).length, greaterThan(10000));
    expect(blocksOf(text, drawn(text)).length, 2601);
    // Nor does a strange one from somebody else keep the app busy.
    for (final one in [r'$a ', '`a ``b ', 'a](b ', '[a ', '*a ', '```card\n```\n', '\$\$\n\$\$\n', '{a ', 'a_ *b ']) {
      final odd = one * (200000 ~/ one.length);
      blocksOf(odd, drawn(odd));
    }
    read('*a ' * 30000 + 'b_ ' * 30000);
    const size = 250000;
    for (final one in [
      '[a](${' ' * size}', 'https://a${'.' * size}a', '${r'$$a$$' * (size ~/ 5)}b', r'\!' * (size ~/ 2), '${'-' * (size ~/ 2)}${' ' * (size ~/ 2)}a',
    ]) {
      read(one);
    }
    expect(watch.elapsedMilliseconds, lessThan(8000));
  });

  test('marks are hidden until one works at them', () {
    const text = '# Title\n- **a** {forecast.cups} [b](https://c.example) \\*';
    expect(shown(text), 'Title\n• a <value 1> b *');
    expect(shown(text, at(3)), '# Title\n• a <value 1> b *');
    expect(shown(text, at(12)), 'Title\n• **a** <value 1> b *');
    expect(shown(text, at(20)), 'Title\n• a {forecast.cups} b *');
    expect(shown(text, at(0, text.length)), text);
  });

  test('a chart that one writes shows below its text', () {
    const text = 'a\n```card\nvalue = 1\n```\nb';
    expect(shown(text), 'a\n<card 1>\nb');
    expect(shown(text, at(12)), 'a\n```card\nvalue = 1\n```\n<card 1>\nb');
    expect(shown(text, at(0)), 'a\n<card 1>\nb');
    expect(drawn(text).insets.keys, ['card 1']);
  });

  test('each part says how it looks and where it is in the text', () {
    const text = 'a **b *c* [d](https://e.example)**\n## f\n> `g`\n---\n```\nh\n```';
    final blocks = blocksOf(text, drawn(text));
    expect([for (final block in blocks) block.looks.join()], ['', 'heading-2', 'quote', 'rule', 'code-block', 'code-block', 'code-block']);
    final parts = blocks.first.parts.cast<WordsPart>();
    expect([for (final part in parts) (part.text, part.looks.join(' '))], [('a ', ''), ('b ', 'bold'), ('c', 'bold italic'), (' ', 'bold'), ('d', 'bold link')]);
    expect(parts.last.address, 'https://e.example/');
    for (final part in parts) {
      expect(text.substring(part.from, part.to), part.text);
    }
    expect(blocks[3].parts, isEmpty);
    // A large equation is all of its block.
    expect(blocksOf('\$\$x\$\$\ny', drawn('\$\$x\$\$\ny')).first.inset, 'equation 1');
    expect(blocksOf('', drawn('')).single.parts, isEmpty);
  });

  test('braces are only values if there is such a step', () => expect(shown('{x} {forecast} {x.y}'), '{x} <value 1> <value 2>'));

  test('more than a story needs stays a text', () {
    final (:marks, :insets) = drawn('![](a.png)\n' * 150 + '```card\n```\n' * 150);
    expect(insets.length, 200);
    expect(marks.whereType<Put>().length, 200);
  });

  test('a link says where it really goes', () {
    String about(String address) => drawn('[a]($address)').marks.whereType<Looks>().map((mark) => mark.about).nonNulls.first;
    expect(about('https://a.example/x'), 'Ctrl-click opens https://a.example/x');
    // A sign that turns the letters around, and a letter that only looks like an `a`.
    expect(about('https://a.example/\u202egpj'), 'Ctrl-click opens https://a.example/%E2%80%AEgpj');
    expect(about('https://\u0430pple.example'), 'Ctrl-click opens https://xn--pple-43d.example/');
    expect(webAddress('https://bücher.example/ä?ö'), 'https://xn--bcher-kva.example/%C3%A4?%C3%B6');
    expect(webAddress('https://例え.テスト'), 'https://xn--r8jz45g.xn--zckzah/');
    expect(webAddress('https://['), null);
    expect(webAddress('https://'), null);
  });

  test('only web pages and letters can be opened', () {
    for (final address in ['https://a.example', 'http://a.example/x?y', 'mailto:a@b.example']) {
      expect(webAddress(address), isNotNull, reason: address);
    }
    for (final address in ['javascript:alert(1)', 'file:///etc/passwd', '//a.example', 'data:text/html,x', 'x', '', ' https://a']) {
      expect(webAddress(address), null, reason: address);
      if (address.trim() == address) expect(drawn('[a]($address)').marks.whereType<Looks>().map((mark) => mark.look), isNot(contains('link')), reason: address);
    }
  });

  test('the board shows how a story begins, in plain words', () {
    String begin(String text) => beginning(text, read(text), (name) => name == 'forecast.busiest' ? 'Saturday' : null);
    expect(begin('# Why *this*\n\nThe **busiest** day\nwill be {forecast.busiest}.\n```card\nx = 1\n```'), 'Why this. The busiest day will be Saturday.');
    expect(begin('- [one](https://a.example)\n- \$x_1\$ {gone.x}\n\n\$\$y\$\$'), '• one • x_1 {gone.x}');
    final long = begin('word ' * 100);
    expect(long.length <= 160 && long.endsWith('word…'), isTrue, reason: long);
    expect(begin(' \n'), '');
  });

  test('the beginnings on the board have the values of the results', () {
    final state = cafeState({'stories': {'forecast': {'text': 'It is {forecast.busiest}, {gone.x}.', 'version': 'v'}, 'daily': {'text': ' ', 'version': 'v'}}});
    final busiest = stepOf(state, 'forecast').looks.first.value;
    expect(beginningsOf(state), {'forecast': 'It is $busiest, {gone.x}.'});
    expect(wordsOfValue('forecast.busiest', state.steps!), busiest);
    expect(wordsOfValue('daily', state.steps!), null);
  });

  test('bold and slanted, on and off again', () {
    for (final (how, before, after) in [
      (write.bold, 'a |b c| d', 'a **|b c|** d'),
      (write.bold, 'a **|b c|** d', 'a |b c| d'),
      (write.bold, 'a |b |c', 'a **|b|** c'),
      (write.bold, 'one tw|o', 'one **tw|o**'),
      (write.bold, 'one **tw|o**', 'one tw|o'),
      (write.bold, 'one | two', 'one **|** two'),
      (write.italic, '|b|', '*|b|*'),
      (write.italic, '**|b|**', '***|b|***'),
      (write.italic, '***|b|***', '**|b|**'),
      (write.bold, '***|b|***', '*|b|*'),
      (write.bold, '*|b|*', '***|b|***'),
    ]) {
      expect(doing(how, before), after, reason: before);
    }
  });

  test('headings and lists change whole lines', () {
    final after = <String>['a\nti|tle\nb'];
    for (var i = 0; i < 4; i++) {
      after.add(doing(write.heading, after.last)!);
    }
    expect(after.skip(1), ['a\n# ti|tle\nb', 'a\n## ti|tle\nb', 'a\n### ti|tle\nb', 'a\nti|tle\nb']);
    expect(doing(write.list, '|a\n\nb|'), '- |a\n\n- b|');
    expect(doing(write.list, '- |a\n\n- b|'), '|a\n\nb|');
    expect(doing(write.list, '|'), '- |');
  });

  test('buttons work in an empty first line, and in a very long text', () {
    expect(doing(write.heading, '|\ntext'), '# |\ntext');
    expect(doing(write.list, '|\ntext'), '- |\ntext');
    expect(doing(write.card('value = 1'), '|\ntext'), '```card\nvalue = 1\n```\n\n|text');
    final watch = Stopwatch()..start();
    for (final text in ['${'*' * 250000}a', '${'a' * 250000} b', '${'\n' * 250000}a']) {
      write.bold(text, at(text.length));
      write.picture('a.png')(text, at(text.length));
    }
    expect(watch.elapsedMilliseconds, lessThan(1000));
  });

  test('links and equations choose what is missing', () {
    expect(doing(write.link, 'see |docs| now'), 'see [docs](|https://|) now');
    expect(doing(write.link, '|https://a.example|'), '[|](https://a.example)');
    expect(doing(write.equation, 'a |x| b'), r'a $|x|$ b');
    expect(doing(write.equation, 'a\n|\nb'), 'a\n\$\$|\$\$\nb');
    expect(doing(write.value('forecast.cups'), 'a |'), 'a {forecast.cups}|');
  });

  test('a chart gets lines of its own', () {
    const card = '```card\nvalue = 1\n```';
    expect(doing(write.card('value = 1\n'), '|'), '$card\n\n|');
    expect(doing(write.card('value = 1'), 'a|b\nc'), 'ab\n\n$card\n\n|c');
    expect(doing(write.card('value = 1'), 'a\n\n|\n\nb'), 'a\n\n$card\n\n|b');
    const text = 'a\n\n$card\n\nb';
    const place = (from: 3, to: 3 + card.length);
    expect(write.withEdit(text, write.changeCard(place, 'value = 2')), text.replaceFirst('1', '2'));
    // What is on a card can have such marks too.
    const other = 'text = """\n```sql\nSELECT 1\n```\n"""\n';
    expect(only<CardInset>(doing(write.card(other), '|')!).first.text, other);
    expect(write.withEdit(text, write.without(text, place)), 'a\n\nb');
  });

  test('Enter and Tab know lists', () {
    expect(doing(write.goOn, '- a|'), '- a\n- |');
    expect(doing(write.goOn, '  9. a|b'), '  9. a\n  10. |b');
    expect(doing(write.goOn, '- a\n- |'), '- a\n|');
    expect(doing(write.goOn, 'a|'), null);
    expect(doing(write.goOn, '|- a'), null);
    expect(doing((text, chosen) => write.shift(text, chosen, 1), '- a|'), '  - a|');
    expect(doing((text, chosen) => write.shift(text, chosen, -1), '  - a|'), '- a|');
    expect(doing((text, chosen) => write.shift(text, chosen, 1), 'a|'), null);
  });
}
