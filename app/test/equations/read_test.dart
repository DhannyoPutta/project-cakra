import 'dart:math';

import 'package:cakrawala_app/equations/read.dart';
import 'package:cakrawala_app/equations/set.dart';
import 'package:cakrawala_app/equations/tree.dart';
import 'package:flutter_test/flutter_test.dart';

String? wrong(String text) {
  try {
    setEquation(readEquation(text), isBlock: true);
    return null;
  } on Mistake catch (mistake) {
    return mistake.why;
  }
}

/// A short way to write a tree.
String tree(Node node) => switch (node) {
  Sign(:final text) => text,
  Group(:final parts, :final kind) => '${kind == 'ord' ? '' : kind}{${parts.map(tree).join(' ')}}',
  Scripts(:final base, :final above,
      :final below) => '(${base == null ? '' : tree(base)}${above == null ? '' : ' ^${tree(above)}'}${below == null ? '' : ' _${tree(below)}'})',
  Fraction(:final above, :final below) => '(${tree(above)} / ${tree(below)})',
  Root(:final body, :final index) => 'root(${tree(body)}${index == null ? '' : ', ${tree(index)}'})',
  Operator(:final sign, :final parts) => 'op(${sign ?? parts.map(tree).join()})',
  Fenced(:final left, :final parts, :final right) => '<$left ${parts.map(tree).join(' ')} $right>',
  Fonted(:final font, :final parts) => '$font(${parts.map(tree).join(' ')})',
  Words(:final parts) => '"${parts.map(tree).join()}"',
  Space(:final size, :final unit) => '$size$unit',
  _ => node.runtimeType.toString(),
};

String read(String text) => readEquation(text).map(tree).join(' ');

void main() {
  test('letters, signs and groups', () {
    expect(read(r'a+\alpha {b c}'), 'a + α {b c}');
    expect(read('a * b - c'), 'a ∗ b − c');
    expect(read('x % a remark\n y'), 'x y');
  });

  test('scripts in any order, and primes', () {
    expect(read('x_i^2'), '(x ^2 _i)');
    expect(read('x^2_i'), '(x ^2 _i)');
    expect(read("f'"), "(f ^{′})");
    expect(read("f''^2_a"), "(f ^{′ ′ 2} _a)");
    expect(read('{}_a'), '({} _a)');
    expect(read('x²₁₂'), '(x ^{2} _{1 2})');
  });

  test('a command takes braces or one sign', () {
    expect(read(r'\frac12 3'), '(1 / 2) 3');
    expect(read(r'\frac{a b}\alpha'), '({a b} / α)');
    expect(read(r'x^\frac12'), '(x ^(1 / 2))');
    expect(read(r'\sqrt[3]{x}'), 'root({x}, {3})');
    expect(read(r'\sqrt x y'), 'root(x) y');
    expect(read(r'{a \over b} c'), '{({a} / {b})} c');
    expect(read(r'n \choose k'), '({n} / {k})');
    expect(read(r'\genfrac(]{0pt}{}ab c'), '(a / b) c');
  });

  test('brackets, fonts and words', () {
    expect(read(r'\left( x \right]'), '<( x ]>');
    expect(read(r'\left. x \right|'), '< x ∣>');
    expect(read(r'\mathbf{x}'), 'Main-Bold(x)');
    expect(read(r'\text{if  $x$ \% so}'), '"if Styled % so"');
    expect(read(r'\operatorname*{ab}_c'), '(op(name(a b)) _c)');
  });

  test('a bar in a set or a braket', () {
    expect(read(r'\set{x | y | z}'), '{ 3.0mu x ∣ y | z 3.0mu }');
    expect(read(r'\Set{x || y | z}'), '<{ 4.0mu x 5.0mu Middle 5.0mu y | z 4.0mu }>');
    expect(read(r'\Braket{a|{b|c}|d}'), '<⟨ a 3.0mu Middle 3.0mu {b | c} 3.0mu Middle 3.0mu d ⟩>');
    expect(wrong(r'\Braket'), 'something is missing at its end, such as a }');
  });

  test('a tag of the equation and of its rows', () {
    List<Tagged> tags(String text) {
      final tags = <Tagged>[];
      setEquation(readEquation(text), isBlock: true, tags: tags);
      return tags;
    }

    expect(tags(r'a \tag{1} = b').map((tag) => (tag.line, tag.down)), [(0, 0)]);
    double width(String text) => joined(setEquation(readEquation(text), isBlock: true).single).width;
    expect(tags(r'a \tag{x 1}').single.box.width, closeTo(width(r'\text{(x 1)}'), 0.001));
    expect(tags(r'a \tag*{x 1}').single.box.width, closeTo(width(r'\text{x 1}'), 0.001));
    expect(tags(r'a \\ b \tag{1}').single.line, 1);
    final rows = tags(r'\begin{align} a &= b \tag{1} \\ c &= d \\ e &= f \tag{3} \end{align}');
    expect([rows.length, rows.first.down < -1, rows.last.down > 1], [2, true, true]);
    expect(tags(r'\begin{aligned} a \\ b \tag{1} \end{aligned}').map((tag) => tag.down), [0]);
    expect(wrong(r'a \tag{1} \tag{2}'), 'it has two tags');
    expect(() => readEquation(r'a \tag{1}', isBlock: false), throwsA(isA<Mistake>().having((one) => one.why, 'why', r'\tag only works in an equation on its own line')));
  });

  test('what it does not know or allow is said', () {
    expect(wrong(r'\nonsense x'), r'\nonsense is not known');
    expect(wrong(r'\href{https://a.b}{x}'), r'\href is not known');
    expect(wrong(r'\includegraphics{https://a.b/c.png}'), r'\includegraphics is not known');
    expect(wrong(r'\htmlId{app}{x}'), r'\htmlId is not known');
    expect(wrong(r'\def\a{b}\a'), r'\def cannot be used here');
    expect(wrong(r'\newcommand{\a}{b}'), r'\newcommand cannot be used here');
    expect(wrong(r'\begin{nothing} \end{nothing}'), r'\begin{nothing} is not known');
    expect(wrong(r'\left a'), 'a is not a bracket');
    expect(wrong(r'\genfrac(){thick}{}ab'), 'thick is not a length');
    expect(wrong('x^2^3'), 'it has two scripts above the same sign');
    expect(wrong("x^2'"), 'it has two scripts above the same sign');
    expect(wrong(r'\kern2parsec'), 'a length is missing');
    expect(wrong(r'\text{a_b}'), r'_ needs a \ before it in words');
    expect(wrong(r'\default'), r'\default is not known');
  });

  test('what is missing is said', () {
    for (final text in [r'\frac{a', r'\frac{a}', 'x^', '{', r'\sqrt[3', r'\text{a', r'\text{$a}', r'\begin{matrix} a', r'x \', '{a^}']) {
      expect(wrong(text), 'something is missing at its end, such as a }', reason: text);
    }
    expect(wrong(r'\left( a'), r'\left has no \right');
    expect(wrong('a}'), 'there is a } without its {');
    expect(wrong(r'a \right)'), r'\right cannot stand there');
    expect(wrong('a & b'), '& cannot stand there');
    expect(wrong(r'\begin{matrix} a \end{pmatrix}'), r'\begin{matrix} ends with \end{pmatrix}');
  });

  test('a huge one is not drawn', () {
    expect(wrong('x' * 2001), 'it is too long');
    expect(wrong('{' * 200 + '}' * 200), 'it is too deep');
    expect(wrong(r'\text{' * 200 + '}' * 200), 'it is too deep');
    expect(wrong(r'\tiny' * 150 + 'x'), 'it is too deep');
    expect(wrong('\\text{${r'\tiny' * 150}x}'), 'it is too deep');
    expect(joined(setEquation(readEquation(r'\Huge{\Huge{\Huge x}}'), isBlock: true).single).height, lessThan(1.1), reason: 'they do not add up');
    expect(wrong(r'\colorbox{red}{' * 110 + '}' * 110), 'it is too deep');
    expect(wrong(r'\colorbox{url(x)}{a}'), 'url(x) is not a colour');
    final rule = setEquation(readEquation(r'\rule[9999em]{9999in}{9999em}'), isBlock: true).single.single;
    expect([rule.width, rule.height], [30, 60]);
    expect(joined(setEquation(readEquation(r'\genfrac(){9999em}0ab'), isBlock: true).single).height, lessThan(60));
    expect(setEquation(readEquation(r'\kern9999999em'), isBlock: true).single.single.width, 30);
  });

  test('many things in each other take no longer for each more', () {
    final watch = Stopwatch()..start();
    for (final one in [r'\hat', r'\widehat', r'\underbrace', r'\sqrt', r'\overset{a}', r'\frac{a}', r'\mathop', r'\boxed', r'\mathbf', r'\cfrac a', r'\cancel', r'\bra', r'\Braket', r'\Set', r'\xcancel', r'\smash', r'\sout']) {
      expect(wrong('${'$one{' * 90}x${'}^2_3' * 90}'), null, reason: one);
      expect(wrong(one * 150 + ' x'), null, reason: one);
    }
    expect(watch.elapsed, lessThan(const Duration(seconds: 3)));
  });

  test('any text gives an equation or a mistake', () {
    final random = Random(7);
    const pieces = [
      r'\frac', r'\sqrt', '{', '}', '[', ']', '^', '_', "'", r'\left(', r'\right)', r'\left', r'\right', r'\middle|', r'\begin{matrix}', r'\end{matrix}',
      r'\begin{cases}', r'\end{cases}', '&', r'\\', 'x', '1', '+', '=',
      r'\text', r'\sum', r'\limits', r'\int', r'\hat', r'\color{red}', r'\displaystyle', ' ', r'$', r'\mathbf', '😀', 'é', r'\', '%', '\n', r'\substack',
      r'\overbrace', r'\xrightarrow', r'\big', r'\hline', r'\hdashline', r'\begin{array}{c:c}', r'\begin{drcases}', r'\end{drcases}', r'\dots', ',',
      r'\phantom', r'\mathrlap', r'\boxed', r'\operatorname*', r'\not', r'\begin{array}{c|c}', r'\end{array}', r'\pmod', r'\stackrel', r'\binom', r'\over',
      r'\rm', r'\widehat', r'\Huge', r'\tiny', r'\choose', r'\atop', r'\above{1pt}', r'\genfrac(]{0pt}0', r'\genfrac{}{}', r'\cancel', r'\sout', r'\colorbox{red}', r'\fcolorbox', r'\rule{1em}', r'\rule[-9em]', '{2pt}', r'\smash', '[t]', r'\mathstrut',
      r'\underbar', r'\bra', r'\Ket', r'\Braket', r'\Set', r'\set', r'\tag{1}', r'\begin{align}', r'\end{align}', '|', r'\|', r'\vdots', r'\bmod', r'\iff', '~',
    ];
    for (var i = 0; i < 20000; i++) {
      final text = [for (var n = random.nextInt(14); n >= 0; n--) pieces[random.nextInt(pieces.length)]].join(random.nextBool() ? ' ' : '');
      try {
        for (final line in setEquation(readEquation(text), isBlock: random.nextBool(), tags: [])) {
          final box = joined(line);
          expect(box.width.isFinite && box.height >= 0 && box.depth >= 0, true, reason: text);
        }
      } on Mistake {
        // It says why.
      } catch (error, stack) {
        fail('$text\n$error\n$stack');
      }
    }
  });

  test('a line can end after a sign between two parts', () {
    expect(setEquation(readEquation('a = b + c'), isBlock: false).single.length, 3);
    expect(setEquation(readEquation(r'a \ne b'), isBlock: false).single.length, 2);
    expect(setEquation(readEquation(r'{a = b}'), isBlock: false).single.length, 1);
    expect(setEquation(readEquation(r'a \\ b = c'), isBlock: true).map((line) => line.length), [1, 2]);
  });

  test('a minus before a number has no spaces', () {
    double width(String text) => joined(setEquation(readEquation(text), isBlock: true).single).width;
    expect(width('-1'), closeTo(0.778 + 0.5, 0.001));
    expect(width('1-1'), closeTo(0.5 + 0.778 + 0.5 + 8 / 18, 0.001));
    expect(width('(-1)'), closeTo(0.778 + 0.5 + 2 * 0.389, 0.001));
  });
}
