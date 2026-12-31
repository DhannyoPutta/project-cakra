import 'dart:typed_data';

import 'package:cakrawala_app/equations/equation.dart';
import 'package:cakrawala_app/look/wear.dart';
import 'package:flutter/rendering.dart';
import 'package:flutter/widgets.dart';
import 'package:flutter_test/flutter_test.dart';

import '../see.dart';

Widget between(String text, {double width = 600}) => Center(
  child: SizedBox(width: width, child: Builder(builder: (context) {
    final look = Look.of(context);
    return Text.rich(TextSpan(style: look.words(), children: [const TextSpan(text: 'where '), ...equationSpans(text, look), const TextSpan(text: ' holds')]));
  })),
);

void main() {
  testWidgets('an equation in a line stands on the line of the words', (tester) async {
    await show(tester, between(r'\frac{a}{b}'));
    final words = tester.renderObject<RenderParagraph>(find.byType(RichText).first);
    final baseline = words.getDryBaseline(words.constraints, TextBaseline.alphabetic)!;
    final drawn = find.byWidgetPredicate((widget) => widget is LeafRenderObjectWidget && widget.runtimeType.toString() == '_Drawn');
    final box = tester.renderObject<RenderBox>(drawn), top = box.localToGlobal(Offset.zero, ancestor: words).dy;
    expect(top + box.getDryBaseline(box.constraints, TextBaseline.alphabetic)!, closeTo(baseline, 0.6));
  });

  testWidgets('a long one goes on in the next line', (tester) async {
    const text = 'a + b + c + d + e + f + g + h + i + j + k + l';
    await show(tester, between(text));
    final one = tester.getSize(find.byType(RichText).first).height;
    await show(tester, between(text, width: 160));
    expect(tester.getSize(find.byType(RichText).first).height, greaterThan(2 * one));
    expect(tester.takeException(), isNull);
  });

  testWidgets('one on its own line is in the middle, and a wide one can be moved', (tester) async {
    await show(tester, const Center(child: SizedBox(width: 300, child: Equation('a = b'))));
    expect(tester.getCenter(find.byType(SingleChildScrollView)).dx, closeTo(720, 1));
    await show(tester, Center(child: SizedBox(width: 300, child: Equation(List.filled(40, 'a').join(' = ')))));
    expect(tester.takeException(), isNull);
    expect(tester.state<ScrollableState>(find.byType(Scrollable)).position.maxScrollExtent, greaterThan(100));
  });

  testWidgets('a tag is at the right end, and the equation stays in the middle', (tester) async {
    final drawn = find.byWidgetPredicate((widget) => widget is LeafRenderObjectWidget && widget.runtimeType.toString() == '_Drawn');
    await show(tester, const Center(child: SizedBox(width: 600, child: Equation(r'a = b \tag{1}'))));
    expect(tester.getCenter(drawn.first).dx, closeTo(720, 1));
    expect(tester.getRect(drawn.last).right, closeTo(1020, 1));
    expect(tester.getRect(drawn.first).top, tester.getRect(drawn.last).top);
    // In a narrow place, it is next to the equation, and both can be moved.
    await show(tester, const Center(child: SizedBox(width: 100, child: Equation(r'a + b + c + d = e \tag{a long one}'))));
    expect(tester.takeException(), isNull);
    expect(tester.state<ScrollableState>(find.byType(Scrollable)).position.maxScrollExtent, greaterThan(100));
    await show(tester, Row(mainAxisSize: MainAxisSize.min, children: const [Equation(r'a \tag{1}')]));
    expect(tester.takeException(), isNull);
    await show(tester, between(r'a \tag{1}'));
    expect(find.textContaining(r'\tag only works in an equation on its own line', findRichText: true), findsOneWidget);
  });

  testWidgets('one with a mistake shows its text and why', (tester) async {
    await show(tester, const Equation(r'\nonsense x'));
    expect(find.textContaining(r'\nonsense x It cannot be drawn: \nonsense is not known.', findRichText: true), findsOneWidget);
    await show(tester, between(r'\frac{a'));
    expect(find.textContaining('It cannot be drawn: something is missing at its end, such as a }.', findRichText: true), findsOneWidget);
    expect(wrongWith(r'\frac{a', isBlock: false), isNotNull);
    expect(wrongWith(r'\frac{a}{b}', isBlock: false), isNull);
  });

  testWidgets('a screen reader hears its text once', (tester) async {
    final handle = tester.ensureSemantics();
    await show(tester, Column(children: [const Equation('a = b'), between('c = d')]));
    expect(find.bySemanticsLabel('a = b'), findsOneWidget);
    expect(find.bySemanticsLabel(RegExp('c = d')), findsOneWidget);
    handle.dispose();
  });

  testWidgets('it changes with its text and the theme', (tester) async {
    await show(tester, const Equation('a'));
    final before = tester.getSize(find.byType(SingleChildScrollView));
    await show(tester, const Equation(r'\frac{a}{b}'), theme: 'light');
    expect(tester.getSize(find.byType(SingleChildScrollView)).height, greaterThan(before.height));
    expect(tester.takeException(), isNull);
  });

  group('what it paints stays near its place', () {
    /// Where anything is painted that is not there with another text of the same size.
    Future<Rect> painted(WidgetTester tester, Widget widget) async {
      Future<Uint8List> pixels(Widget shown) async {
        await show(tester, Center(child: SizedBox(width: 600, child: Column(mainAxisSize: MainAxisSize.min, children: [shown]))));
        expect(tester.takeException(), isNull);
        final boundary = tester.renderObject<RenderRepaintBoundary>(find.byType(RepaintBoundary).first);
        return (await tester.runAsync(() async => (await (await boundary.toImage()).toByteData())!.buffer.asUint8List()))!;
      }

      final own = await pixels(widget), empty = await pixels(const SizedBox());
      var place = Rect.zero;
      for (var i = 0; i < own.length; i += 4) {
        if (own[i] == empty[i] && own[i + 1] == empty[i + 1] && own[i + 2] == empty[i + 2]) continue;
        final one = Rect.fromLTWH((i ~/ 4 % 1440).toDouble(), (i ~/ 4 ~/ 1440).toDouble(), 1, 1);
        place = place == Rect.zero ? one : place.expandToInclude(one);
      }
      return place;
    }

    const large = r'\Huge\smash{\color{red}\rule[-15em]{30em}{30em}}';
    // A wider one can be moved, and shows only in its place.
    const small = r'x\smash{\rule[-15em]{20em}{30em}}';
    testWidgets('on its own line', (tester) async {
      final place = await painted(tester, const Equation('$small\\rlap{$large}'));
      expect(place.height, inInclusiveRange(20, 120));
      expect([place.left >= 380, place.right <= 1060], [true, true], reason: '$place');
    });

    testWidgets('between words', (tester) async {
      for (final text in [large, '\\rlap{$large}', '\\llap{$large}', r'\kern-30em\rule{30em}{1em}\kern30em']) {
        await show(tester, Align(child: SizedBox(width: 600, child: Builder(builder: (context) => Text.rich(TextSpan(children: equationSpans(text, Look.of(context))))))));
        final line = tester.getRect(find.byType(RichText).first), place = await painted(tester, Builder(builder: (context) => Text.rich(TextSpan(children: equationSpans(text, Look.of(context))))));
        expect(line.inflate(50).expandToInclude(place) == line.inflate(50), isTrue, reason: '$text: $place around $line');
      }
    });

    testWidgets('but nothing usual is cut', (tester) async {
      for (final (one, other) in [
        (r'\smash{\int_0^1 x\,dx}', r'\int_0^1 x\,dx'), (r'\smash{\begin{pmatrix}a\\b\\c\end{pmatrix}}', r'\begin{pmatrix}a\\b\\c\end{pmatrix}'),
        (r'\smash[b]{\underbrace{a+b}_{n}}', r'\underbrace{a+b}_{n}'), (r'\smash{\frac{\frac{a}{b}}{\frac{c}{d}}}', r'\frac{\frac{a}{b}}{\frac{c}{d}}'),
        (r'\rlap{\text{ by the first rule}}', r'\text{ by the first rule}'), (r'\llap{\text{by the first rule }}', r'\text{by the first rule }'),
      ]) {
        final cut = await painted(tester, Equation(one)), whole = await painted(tester, Equation(other));
        expect([cut.width, cut.height], [closeTo(whole.width, 1.1), closeTo(whole.height, 1.1)], reason: one);
      }
    });
  });
}
