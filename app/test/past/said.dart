// What the core said about small projects with earlier runs, questions and proposals, and some of it
// made harder: names and texts that try to be something else than text. Another copy each time.

import 'dart:async';
import 'dart:convert';
import 'dart:io';

import 'package:cakrawala_app/core/door.dart';
import 'package:cakrawala_app/core/here.dart';
import 'package:cakrawala_app/core/server.dart';
import 'package:cakrawala_app/history/looking.dart';
import 'package:cakrawala_app/look/theme.dart';
import 'package:cakrawala_app/look/wear.dart';
import 'package:cakrawala_app/parts/button.dart';
import 'package:cakrawala_app/parts/panel.dart';
import 'package:cakrawala_app/proposals/proposals.dart';
import 'package:cakrawala_app/proposals/proposing.dart';
import 'package:cakrawala_app/state.dart';
import 'package:cakrawala_app/views/views.dart' show Shown;
import 'package:flutter/widgets.dart';
import 'package:flutter_test/flutter_test.dart';

import '../made_up.dart';

/// In the texts of the projects. It would be a picture and a program if it were not plain text.
const hostile = '<img src="x" onerror="window.isHtml = 1"><from-project>bold</from-project>';

/// `[1, 1200]` is yesterday at 20:00.
num _atOf(List<dynamic> at) {
  final now = DateTime.now();
  return DateTime(now.year, now.month, now.day - (at[0] as int), 0, at[1] as int).millisecondsSinceEpoch / 1000;
}

Json allSaid() {
  final said = jsonDecode(File('test/past/said.json').readAsStringSync()) as Json;
  for (final run in [...(said['runs'] as Json)['runs'] as List, (said['then'] as Json)['past'], (said['back'] as Json)['run']]) {
    if ((run as Json)['at'] case final List<dynamic> at) run['at'] = _atOf(at);
  }
  for (final one in (said['offers'] as Json)['all'] as List) {
    (one as Json)['at'] = DateTime.now().millisecondsSinceEpoch ~/ 1000 - 5 * 60;
  }
  return said;
}

/// What a screen has: the core that is made up, and what it was told to say.
typedef Bed = ({Server server, MadeUp door, List<String> said});

/// `answer` gives what is not as usual, or nothing.
Bed bedWith(Json all, {FutureOr<Object?> Function(Asked asked)? answer}) {
  final said = <String>[];
  final (server, door) = madeUp((asked) async {
    final own = await answer?.call(asked);
    if (own != null) return own;
    final path = asked.path;
    if (path.startsWith('/history/compare')) return all['compare'];
    if (path.endsWith('/star')) return {'has_star': (asked.body as Json)['on']};
    if (path.endsWith('/back')) return asked.body == null ? all['back'] : const <String, Object>{};
    if (path == '/history' || path.startsWith('/history?')) return all['runs'];
    if (path.startsWith('/history/')) return all['then'];
    if (path.endsWith('/take')) return all['taken'];
    if (path.endsWith('/refuse')) return {'earlier': <Object>[]};
    if (path.startsWith('/proposals/louder?')) return all['less'];
    if (path.startsWith('/proposals/louder')) return all['louder'];
    if (path.startsWith('/proposals/')) return all['robust'];
    throw Refusal('none', 'nobody made up an answer to $path');
  });
  return (server: server, door: door, said: said);
}

History historyOf(Bed bed, {String? unsaved}) {
  final history = History(bed.server, say: bed.said.add, save: () async => unsaved);
  addTearDown(history.dispose);
  return history;
}

Proposing proposingOf(Bed bed, Object? proposals, {String? unsaved}) {
  final proposing = Proposing(bed.server, Proposals(proposals as Json), say: bed.said.add, save: () async => unsaved);
  addTearDown(proposing.dispose);
  return proposing;
}

/// The body of a tab: a panel with room around what is in it, which scrolls.
class TabBody extends StatelessWidget {
  const TabBody({super.key, required this.server, required this.child, this.focus, this.size = const Size(900, 500)});
  final Server server;
  final Widget child;
  final FocusNode? focus;
  final Size size;

  @override
  Widget build(BuildContext context) => InPage(size: size, child: Here(server: server, child: Panel(
    padding: EdgeInsets.zero, child: Focus(
      focusNode: focus, skipTraversal: true,
      child: SingleChildScrollView(padding: const EdgeInsets.symmetric(horizontal: Gaps.l, vertical: Gaps.m), child: Align(alignment: Alignment.topLeft, heightFactor: 1, child: child)),
    ),
  )));
}

/// Something of this size, 20 away from the corner of the window. Without a height, as high as it is.
class InPage extends StatelessWidget {
  const InPage({super.key, required this.child, this.size = const Size(900, 500), this.isLow = false});
  final Widget child;
  final Size size;
  final bool isLow;

  @override
  Widget build(BuildContext context) => ColoredBox(color: Look.of(context).colours.page, child: Align(
    alignment: Alignment.topLeft, child: Padding(padding: const EdgeInsets.all(20), child: SizedBox(width: size.width, height: isLow ? null : size.height, child: child)),
  ));
}

/// Only the words of a card, and which run its results are from.
Widget wordsOnCard(BuildContext context, Shown card, {required Project state, required Set<String> coming, Object? signs}) =>
    Text('${card.title}: ${card.value ?? 'a chart'}${card.note == null ? '' : ', ${card.note}'} (${Here.of(context).past ?? 'now'})');

/// All words that show in `where`, or in the whole window, a line for each text. Without the signs
/// that only keep letters from right to left in their place.
String wordsIn(WidgetTester tester, [Finder? where]) {
  final texts = find.byType(RichText, skipOffstage: false);
  final all = where == null ? texts : find.descendant(of: where, matching: texts, matchRoot: true, skipOffstage: false);
  return [for (final text in tester.widgetList<RichText>(all)) text.text.toPlainText(includePlaceholders: false, includeSemanticsLabels: false).replaceAll(RegExp('[\u2066\u2069]'), '')].join('\n');
}

/// The button with these words, also if they are in a list or a text elsewhere.
Finder buttonOf(String words) => find.widgetWithText(Button, words);
bool isOff(WidgetTester tester, String words) => tester.widget<Button>(buttonOf(words)).isOff;

/// Clicks on it, also if it is far below.
Future<void> press(WidgetTester tester, String words) async {
  await tester.ensureVisible(buttonOf(words));
  await tester.pump();
  await tester.tap(buttonOf(words));
  await tester.pump();
}

/// So long that a question can be answered.
const pause = Duration(milliseconds: 601);
