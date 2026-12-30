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
}
