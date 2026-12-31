// Pictures of equations to look at, with `SEE`.

import 'package:cakrawala_app/equations/equation.dart';
import 'package:cakrawala_app/look/wear.dart';
import 'package:flutter/widgets.dart';
import 'package:flutter_test/flutter_test.dart';

import '../see.dart';
import 'sizes_test.dart' show blocks, inLines;

void main() {
  for (final theme in ['dark', 'light']) {
    testWidgets('all equations are drawn, $theme', (tester) async {
      await show(tester, size: const Size(760, 6400), theme: theme, Builder(builder: (context) {
        final look = Look.of(context);
        return ColoredBox(color: look.colours.card, child: Column(crossAxisAlignment: CrossAxisAlignment.start, spacing: 12, children: [
          for (final (text, _, _, _) in blocks) Row(children: [Flexible(child: Equation(text, size: 20))]),
          for (final text in [r'E = mc^2 \tag{1}', r'\begin{align} a &= b + \frac{c}{d} \tag{2} \\ e &= f \\ g &= h \tag*{end} \end{align}']) Equation(text, size: 20),
          for (final (text, _, _, _) in inLines) Text.rich(TextSpan(children: equationSpans(text, look, size: 20))),
        ]));
      }));
      expect(tester.takeException(), isNull);
      await see(tester, 'equations-$theme');
    });

    testWidgets('equations between words, $theme', (tester) async {
      await show(tester, size: const Size(420, 330), theme: theme, Builder(builder: (context) {
        final look = Look.of(context);
        return ColoredBox(color: look.colours.card, child: Padding(
          padding: const EdgeInsets.all(16),
          child: Text.rich(TextSpan(style: look.words(), children: [
            const TextSpan(text: 'The mean '), ...equationSpans(r'\bar{x} = \frac{1}{n}\sum_{i=1}^n x_i', look),
            const TextSpan(text: ' of a sample is close to '),
            ...equationSpans(r'\mu', look), const TextSpan(text: ', with an error of about '), ...equationSpans(r'\sigma / \sqrt{n}', look),
            const TextSpan(text: '. So '),
            ...equationSpans(r'\mu \in \left[\bar{x} - 1.96 \frac{s}{\sqrt{n}},\ \bar{x} + 1.96 \frac{s}{\sqrt{n}}\right]', look),
            const TextSpan(text: ' in 95% of all samples, and '),
            ...equationSpans(r'\hat{\beta}_0 + \hat{\beta}_1 x_1 + \hat{\beta}_2 x_2 + \dots + \hat{\beta}_k x_k = \hat{y}', look),
            const TextSpan(text: ' is a line. One with a mistake: '),
            ...equationSpans(r'\frac{a}{\nonsense}', look),
            ])),
        ));
      }));
      expect(tester.takeException(), isNull);
      await see(tester, 'equations-words-$theme');
    });
  }
}
