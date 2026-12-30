import 'dart:io';
import 'dart:ui' as ui;

import 'package:cakrawala_app/look/themes/dark.dart';
import 'package:cakrawala_app/look/themes/light.dart';
import 'package:cakrawala_app/parts/chart/for_cards.dart';
import 'package:cakrawala_app/parts/chart/marked_view.dart';
import 'package:cakrawala_app/parts/chart/sheet_view.dart';
import 'package:cakrawala_app/parts/saving/passing.dart';
import 'package:cakrawala_app/views/card_parts.dart' show CardNow;
import 'package:flutter/widgets.dart';
import 'package:flutter_test/flutter_test.dart';

import '../../see.dart';
import '../chart/cards.dart';

const hostile = '<img src="x" onerror="window.isHtml = 1"><from-project>bold</from-project>';

/// The words of the drawing that somebody sees, in the order of the file.
List<String> wordsIn(String svg) => [
  for (final found in RegExp(r'<text [^>]*>([^<]*)</text>').allMatches(svg))
    found[1]!.replaceAll('&lt;', '<').replaceAll('&gt;', '>').replaceAll('&quot;', '"').replaceAll('&amp;', '&'),
];

void main() {
  /// Shows a card and saves it as a drawing.
  Future<String> drawn(WidgetTester tester, Widget card, {String theme = 'dark'}) async {
    final now = CardNow()..paper = (theme == 'dark' ? dark : light).colours.card;
    addTearDown(now.dispose);
    await show(tester, Align(alignment: Alignment.topLeft, child: RepaintBoundary(key: now.around, child: card)), theme: theme);
    await images(tester);
    final saving = drawing(now);
    await tester.pump();
    return (await tester.runAsync(() => saving))!;
  }

  void keep(String svg, String name) {
    if (Platform.environment['SEE'] case final folder?) File('$folder/$name.svg').writeAsStringSync(svg);
  }

  for (final title in ['Stacked', 'Text with marks', 'Image with marks', 'Table with bars', 'Table with colours', 'Heatmap', 'Sankey diagram', 'Number with change', 'Two results']) {
    testWidgets('$title as a drawing needs nothing of the app', (tester) async {
      final svg = await drawn(tester, PartCard(exampleOf(title)));
      keep(svg, title.toLowerCase().replaceAll(' ', '-'));
      expect(wordsIn(svg).first, title);
      // What a project says is only ever words.
      for (final odd in ['<img', '<script', '<foreignObject', '<from-project', 'class=', 'style=', 'var(', 'NaN', 'null', 'Infinity']) {
        expect(svg.contains(odd), isFalse, reason: odd);
      }
      final names = {for (final found in RegExp('<([a-zA-Z]+)').allMatches(svg)) found[1]};
      expect(names.difference({'svg', 'g', 'rect', 'path', 'text', 'image', 'clipPath', 'linearGradient', 'stop'}), isEmpty);
    });
  }

  testWidgets('the name of a drink is there as words, and cut where the app cuts it', (tester) async {
    final svg = await drawn(tester, PartCard(exampleOf('Stacked')));
    expect(wordsIn(svg).join(), contains(hostile));
    expect(RegExp('<path ').allMatches(svg).length, greaterThan(1));
    final marked = wordsIn(await drawn(tester, PartCard(exampleOf('Text with marks')))).join();
    expect(marked, allOf(contains('flat white'), contains('harbour')));
    final image = await drawn(tester, PartCard(exampleOf('Image with marks')));
    expect(image, matches(RegExp('<image [^>]*href="data:image/png;base64,')));
    expect(wordsIn(image).where((words) => words.startsWith('<img') && words.endsWith('…')), isNotEmpty);
  });

  testWidgets('what one would have to scroll to is not in the drawing', (tester) async {
    final text = await drawn(tester, SizedBox(width: 200, child: Builder(builder: (context) => TextView(text: exampleOf('Text with marks').figure.json as dynamic, title: 'T'))));
    expect(text, contains('<clipPath'));
    final table = await drawn(tester, SizedBox(width: 120, child: SheetView(sheet: exampleOf('Table with bars').figure.json as dynamic, title: 'T')));
    final window = RegExp(r'<clipPath id="[^"]*"><rect x="0" y="0" width="120"');
    expect(table, matches(window));
  });

  testWidgets('it ends below the last thing', (tester) async {
    final svg = await drawn(tester, SizedBox(height: 800, child: Align(alignment: Alignment.topLeft, child: PartCard(exampleOf('Stacked')))));
    expect(double.parse(RegExp('height="([0-9.]+)"').firstMatch(svg)![1]!), inInclusiveRange(300, 450));
  });

  testWidgets('a name that is turned off is so in the drawing too', (tester) async {
    final now = CardNow();
    addTearDown(now.dispose);
    await show(tester, Align(alignment: Alignment.topLeft, child: RepaintBoundary(key: now.around, child: PartCard(exampleOf('Stacked')))));
    await tester.tap(find.textContaining('Coffee', findRichText: true).first);
    await tester.pump();
    final saving = drawing(now);
    await tester.pump();
    final svg = (await tester.runAsync(() => saving))!;
    expect(svg, matches(RegExp('<text [^>]*text-decoration="line-through"[^>]*>Coffee</text>')));
    expect(svg, contains('opacity="0.45"'));
  });

  testWidgets('a picture has nothing that only somebody with a pointer needs', (tester) async {
    final now = CardNow()..paper = dark.colours.card;
    addTearDown(now.dispose);
    const black = SizedBox.square(dimension: 20, child: ColoredBox(color: Color(0xff000000)));
    await show(tester, Align(alignment: Alignment.topLeft, child: Taking(isTaken: now.isTaken, child: RepaintBoundary(key: now.around, child: const Passing(child: black)))));
    final saving = now.picture();
    await tester.pump();
    await tester.runAsync(() async {
      final image = (await (await ui.instantiateImageCodec((await saving)!)).getNextFrame()).image;
      final pixels = (await image.toByteData())!;
      expect(Color.fromARGB(255, pixels.getUint8(0), pixels.getUint8(1), pixels.getUint8(2)), dark.colours.card);
      image.dispose();
    });
  });

  testWidgets('a picture is three times as large, on the colour of the card', (tester) async {
    final now = CardNow()..paper = dark.colours.card;
    addTearDown(now.dispose);
    await show(tester, Align(alignment: Alignment.topLeft, child: RepaintBoundary(key: now.around, child: PartCard(exampleOf('Stacked')))));
    final wide = tester.getSize(find.byType(PartCard)).width, saving = now.picture();
    await tester.pump();
    await tester.runAsync(() async {
      final image = (await (await ui.instantiateImageCodec((await saving)!)).getNextFrame()).image;
      expect(image.width, wide * 3);
      expect(image.height, greaterThan(600));
      final pixels = (await image.toByteData())!, at = (4 * image.width + 4) * 4;
      expect(Color.fromARGB(255, pixels.getUint8(at), pixels.getUint8(at + 1), pixels.getUint8(at + 2)), dark.colours.card);
      image.dispose();
    });
  });
}
