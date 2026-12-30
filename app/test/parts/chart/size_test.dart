// The words of a figure are as large as those around it: 13 on a card of the Views, on the canvas and
// in a story, and 14 where nothing else says so.

import 'package:cakrawala_app/look/theme.dart';
import 'package:cakrawala_app/parts/chart/figure_view.dart';
import 'package:cakrawala_app/parts/chart/large_view.dart';
import 'package:cakrawala_app/parts/chart/marked_view.dart';
import 'package:cakrawala_app/views/view_card.dart' show CardGround;
import 'package:flutter/widgets.dart';
import 'package:flutter_test/flutter_test.dart';

import 'cards.dart';
import 'pointing_test.dart' show chart, legends, mouseIn, now, on, settle, tip;
import '../../see.dart';

/// The sizes and the heights of a line of all words below it.
Set<(double, double)> sizesOf(WidgetTester tester, Finder below) {
  final all = <(double, double)>{};
  void read(InlineSpan span, TextStyle? around) {
    final style = around?.merge(span.style) ?? span.style!;
    if (span is! TextSpan) return;
    if ((span.text ?? '').trim() != '') all.add((style.fontSize!, (style.height! * style.fontSize! * 10).round() / 10));
    for (final child in span.children ?? const <InlineSpan>[]) {
      read(child, style);
    }
  }

  for (final one in tester.widgetList<RichText>(find.descendant(of: below, matching: find.byType(RichText), matchRoot: true))) {
    read(one.text, null);
  }
  return all;
}

void main() {
  Future<void> showOn(WidgetTester tester, Example example, {required bool isCard}) async {
    final view = FigureView(figure: example.figure, title: example.title, look: example.look, askImage: askImage, above: 8);
    await show(tester, Center(child: SizedBox(width: 370, child: isCard ? CardGround(child: view) : view)), size: const Size(1000, 900));
    await images(tester);
  }

  for (final (isCard, size, line) in const [(true, Fonts.calm, Fonts.line), (false, Fonts.size, Fonts.height * Fonts.size)]) {
    final where = isCard ? 'on a card' : 'without a card', usual = {(size, line)};

    testWidgets('what stands around a chart and the box on it are $size $where', (tester) async {
      final example = examples.firstWhere((one) => one.legend != null && one.now != null && one.about != null && one.points.isNotEmpty);
      await showOn(tester, example, isCard: isCard);
      expect(sizesOf(tester, find.byType(SoftLine).first), usual);
      expect(sizesOf(tester, now), usual);
      expect(sizesOf(tester, legends.first), {(size, Heights.low)});
      final mouse = await mouseIn(tester), point = example.points.first;
      await mouse.moveTo(on(tester.getRect(chart.first), point.across, point.down));
      await settle(tester);
      expect(tip, findsOneWidget);
      expect(sizesOf(tester, tip), usual);
    });

    testWidgets('a marked text and what a large number is are $size $where', (tester) async {
      await showOn(tester, examples.firstWhere((one) => one.figure.is_ == 'text'), isCard: isCard);
      expect(sizesOf(tester, find.byType(TextView)), containsAll([(size, 2 * size)]));
      await showOn(tester, examples.firstWhere((one) => one.figure.is_ == 'number'), isCard: isCard);
      expect(sizesOf(tester, find.byType(LargeView)), {(Fonts.look, isCard ? line : Fonts.look * Fonts.height), (size, line)});
    });
  }
}
