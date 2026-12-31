// What stands around the widgets of these tests: the project, and things that other parts draw.

import 'dart:typed_data';

import 'package:cakrawala_app/core/here.dart';
import 'package:cakrawala_app/giving/giving.dart';
import 'package:cakrawala_app/look/theme.dart';
import 'package:cakrawala_app/parts/toast.dart';
import 'package:cakrawala_app/look/wear.dart';
import 'package:cakrawala_app/parts/saving/save.dart';
import 'package:cakrawala_app/views/card_parts.dart';
import 'package:flutter/widgets.dart';
import 'package:flutter_test/flutter_test.dart';

import '../see.dart';
import 'told.dart';

export 'package:flutter/services.dart' show LogicalKeyboardKey;

class _Drawn extends StatelessWidget {
  const _Drawn(this.words, this.high);
  final String words;
  final double high;

  @override
  Widget build(BuildContext context) => Container(height: high, color: Look.of(context).colours.well, alignment: Alignment.center, child: Text(words));
}

/// What is saved goes here.
class Kept implements Files {
  final names = <String>[];

  @override
  Future<void> give(String name, Uint8List bytes) async => names.add(name);
}

final kept = Kept();

/// The words say what was given, instead of drawing it.
final parts = CardParts(
  figure: (context, charted) => _Drawn('${charted.figure['is']} of ${charted.title}', charted.isSmall ? 170 : 220),
  table: (context, rows) => _Drawn('${(rows['rows'] as List).length} rows', 100),
  page: (context, page) => _Drawn('${page.type} of ${page.step}', 60),
  files: kept, styled: (charted) => charted.figure, drawing: (card) async => '<svg/>',
);

/// Shows it in a window with a page that scrolls, as the panel does.
Future<void> put(WidgetTester tester, Told core, Widget child, {Size size = const Size(1100, 900), String theme = 'dark', bool scrolls = true}) async {
  final toasts = Toasts(), giving = Giving(toasts);
  addTearDown(toasts.dispose);
  addTearDown(giving.dispose);
  await show(tester, Here(server: core.server, child: CanGive(giving: giving, child: scrolls ? SingleChildScrollView(padding: const EdgeInsets.all(Gaps.l), child: child) : child)), size: size, theme: theme);
  await settle(tester);
}

/// Until nothing asks the core any more, also what was asked because of an answer.
Future<void> settle(WidgetTester tester) async {
  for (var i = 0; i < 6; i++) {
    await tester.pump(const Duration(milliseconds: 20));
  }
}

Finder press(String words) => find.bySemanticsLabel(words);

Future<void> tap(WidgetTester tester, Finder what) async {
  await tester.ensureVisible(what);
  await tester.pump();
  await tester.tap(what);
  await settle(tester);
}

/// All words that show, one line for each piece.
String wordsIn(WidgetTester tester, [Finder? where]) {
  final all = where == null ? find.byType(RichText) : find.descendant(of: where, matching: find.byType(RichText));
  return tester.widgetList<RichText>(all).map((one) => one.text.toPlainText(includePlaceholders: false)).join('\n');
}
