// Bars that are thinner than two pixels share some of them. The graphics card would add their colours
// up there, and orange beside blue looks pink. `flutter test` paints without a graphics card, so the
// picture says something only with `flutter test --enable-impeller`.

import 'dart:ui' as ui;

import 'package:cakrawala_app/look/themes/dark.dart';
import 'package:cakrawala_app/parts/chart/figure.dart';
import 'package:cakrawala_app/parts/chart/figure_view.dart';
import 'package:cakrawala_app/parts/chart/painting.dart';
import 'package:cakrawala_app/parts/chart/paper.dart';
import 'package:cakrawala_app/parts/chart/pieces.dart';
import 'package:cakrawala_app/parts/chart/plot.dart';
import 'package:flutter/rendering.dart';
import 'package:flutter/widgets.dart';
import 'package:flutter_test/flutter_test.dart';

import '../../see.dart';

Figure barsOf(int many) => Figure(<String, dynamic>{
  'is': 'chart', 'about': 'cups by day', 'now': <dynamic>[], 'left_out': <dynamic>[], 'bars': 'beside', 'answers': 'nearest',
  'up': <String, dynamic>{'from': null, 'is': 'number', 'is_whole': false, 'name': null, 'to': null},
  'across': <String, dynamic>{'from': null, 'is': 'words', 'name': null, 'to': null, 'words': [for (var i = 0; i < many; i++) 'day $i']},
  'series': [for (final (name, colour) in const [('coffee', 'blue'), ('tea', 'orange'), ('chocolate', 'green')]) <String, dynamic>{'name': name, 'colour': colour}],
  'marks': [for (var s = 0; s < 3; s++) <String, dynamic>{'is': 'bars', 'series': s, 'points': [for (var i = 0; i < many; i++) [i, (100 + i * 37 % 50) / (1 + 1.5 * s)]]}],
});

void main() {
  test('thin bars beside each other are painted one series after the other', () {
    List<bool> apart(int many) {
      final paper = Paper(dark.colours), plot = plotOf(Chart(barsOf(many).json), paper, 260, 140) as Plot;
      return [for (final piece in marksOf(plot, paper)) if (piece is PathPiece && piece.fill != null) piece.isApart];
    }
    // The first one has nothing below it.
    expect(apart(42), [false, true, true]);
    expect(apart(4), [false, false, false]);
  });

  testWidgets('orange beside blue does not look pink', (tester) async {
    await show(tester, Align(
      alignment: Alignment.topLeft,
      child: Transform.scale(scale: 0.7, alignment: Alignment.topLeft, child: SizedBox(width: 260, child: FigureView(figure: barsOf(42), title: 'Drinks', isSmall: true))),
    ), size: const Size(300, 260));
    await see(tester, 'thin');
    final bytes = await tester.runAsync(() async {
      final image = await tester.renderObject<RenderRepaintBoundary>(find.byType(RepaintBoundary).first).toImage();
      return image.toByteData(format: ui.ImageByteFormat.rawRgba);
    });
    // Below the legend.
    final seen = bytes!.buffer.asUint8List().skip(300 * 4 * 50).toList(), pink = {
      for (var i = 0; i < seen.length; i += 4) if (seen[i] > 170 && seen[i + 2] > 105 && seen[i + 2] < seen[i]) seen.sublist(i, i + 3).toString(),
    };
    expect(pink, isEmpty);
  });
}
