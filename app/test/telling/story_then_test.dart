import 'dart:convert';

import 'package:cakrawala_app/core/door.dart';
import 'package:cakrawala_app/core/here.dart';
import 'package:cakrawala_app/history/history.dart';
import 'package:cakrawala_app/story/story_then.dart';
import 'package:flutter/widgets.dart';
import 'package:flutter_test/flutter_test.dart';

import '../see.dart';
import 'around.dart';
import 'told.dart';

const _card = '```card\ntitle = "Cups then"\nvalue = "total"\n```';

/// The project as it was in run 3, when `total` was 17.
Then _then() {
  final state = Told.state({'past': {'id': 3, 'at': 1767000000, 'grade': 'light', 'has_star': false, 'is_kept': true, 'took': '2 s'}});
  for (final step in state.json['steps'] as List) {
    if ((step as Json)['name'] == 'total') step.addAll(jsonDecode(jsonEncode(step).replaceAll('4918', '17')) as Json);
  }
  return Then(state.json);
}

void main() {
  late List<String> asked;
  late Told core;
  String? text;
  setUp(() {
    asked = [];
    core = Told((path, body) {
      asked.add(body == null ? path : '$path ${(body as Json)['past']}');
      return switch (path) {
        '/steps/daily/story?past=3' => {'file': 'stories/daily.md', 'text': text, 'version': null, 'why': null},
        '/stories/cards' => {'cards': [{'title': 'Cups then', 'value': 'total'}]},
        _ => null,
      };
    });
  });
  Future<void> show_(WidgetTester tester) => put(
    tester, core, Here(server: core.server.asOf(3), child: StoryThen(step: 'daily', state: _then(), parts: parts)), size: const Size(760, 300), scrolls: false,
  );

  testWidgets('it has the values and cards of its run, and nothing to change them', (tester) async {
    text = '# As it was\n\nWe sold **{total}** cups.\n\n$_card\n\nThe end.';
    final hold = tester.ensureSemantics();
    await show_(tester);
    expect(wordsIn(tester), allOf(contains('17'), contains('Cups then'), isNot(contains('4918'))));
    expect(asked, isNotEmpty);
    expect(asked.where((one) => !one.endsWith('past=3') && !one.endsWith(' 3')), isEmpty);
    expect(press('Heading'), findsNothing);
    expect(find.bySemanticsLabel(RegExp('More of|Change')), findsNothing);
    final written = tester.widget<EditableText>(find.byType(EditableText));
    expect((written.readOnly, written.controller.text), (true, text));
    await see(tester, 'story-then');
    hold.dispose();
  });

  testWidgets('its charts can be copied and saved, and nothing else', (tester) async {
    text = '# As it was\n\n$_card';
    final before = core.answer;
    core.answer = (path, body) => path == '/stories/cards'
        ? {'cards': [{'title': 'Cups then', 'across': 'day', 'draw': [{'way': 'line', 'from': 'daily', 'columns': ['cups']}]}]} : before!(path, body);
    final hold = tester.ensureSemantics();
    await show_(tester);
    expect(press('Copy the chart, the card Cups then'), findsOne);
    expect(press('Download the chart, the card Cups then'), findsOne);
    expect(find.bySemanticsLabel(RegExp('More about')), findsNothing);
    hold.dispose();
  });

  testWidgets('the keyboard scrolls it, also after a click in its words', (tester) async {
    text = [for (var i = 1; i < 60; i++) 'Line $i.'].join('\n\n');
    await show_(tester);
    final way = tester.widgetList<Scrollable>(find.byType(Scrollable)).firstWhere((one) => one.axisDirection == AxisDirection.down && one.controller != null).controller!;
    await tester.tapAt(const Offset(300, 100));
    await settle(tester);
    await tester.sendKeyEvent(LogicalKeyboardKey.arrowDown);
    await settle(tester);
    expect(way.offset, 40);
    await tester.sendKeyEvent(LogicalKeyboardKey.pageDown);
    await settle(tester);
    expect(way.offset, greaterThan(200));
  });

  testWidgets('a step without a story in that run says so', (tester) async {
    text = null;
    await show_(tester);
    expect(wordsIn(tester), contains('This step had no story in this run.'));
  });
}
