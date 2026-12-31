// What somebody wants to copy from the board can be marked with the mouse: what is wrong and where, what a project
// wants to run, and what the tabs say.

import 'package:cakrawala_app/canvas/canvas.dart' show Canvas;
import 'package:cakrawala_app/parts/press.dart';
import 'package:cakrawala_app/parts/tabs.dart' as tabs show Tab;
import 'package:flutter/gestures.dart';
import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart' hide Canvas;
import 'package:flutter_test/flutter_test.dart';

import 'cafe.dart';
import 'mark.dart';
import 'past/said.dart' show allSaid;
import 'whole.dart';

void main() {
  late String? Function() copied;

  Future<OneBoard> board(WidgetTester tester, [Map<String, dynamic>? state, Size size = const Size(1440, 900)]) async {
    final board = OneBoard(tester);
    copied = clipboard(tester);
    await board.open(state, size);
    return board;
  }

  Finder words(String part) => find.textContaining(part, findRichText: true).hitTestable().first;

  Future<String?> take(WidgetTester tester, String from, [String? to]) async {
    await mark(tester, words(from), words(to ?? from));
    await copy(tester);
    return copied();
  }

  testWidgets('a mistake with its file and line, and what is below it', (tester) async {
    final one = await board(tester, cafeWith(changed: broken));
    expect(await take(tester, 'nknown key', 'Repair the file'), allOf(startsWith('cakrawala.toml:3 '), contains('cod'), contains('\nRepair the file')));
    await one.close();
  }, variant: TargetPlatformVariant.desktop());

  testWidgets('the lines at the top, from the first to the last', (tester) async {
    final one = await board(tester, cafeWith(changed: {
      'trouble': 'No place is left on the disk', 'warnings': [{'file': 'cakrawala.toml', 'line': 7, 'message': 'warning: `cups` is not used', 'help': null}],
    }));
    expect(await take(tester, 'No place is left', 'is not used'), allOf(startsWith('No place is left on the disk\n'), contains('cakrawala.toml:7'), endsWith('cups is not used')));
    // How heavy it is and why, in the row above.
    expect(await take(tester, 'grows fastest'), contains('192 MB in chart'));
    // The button in that row still opens what it opens.
    await tester.hit(find.text(cafeState().overall!.words).first);
    expect(find.text('How heavy this project is'), findsOneWidget);
    expect(await take(tester, '192 MB'), isNotEmpty);
    await one.close();
  });

  testWidgets('what a project wants to run, with its folder', (tester) async {
    final rich = allSaid()['rich'] as Map<String, dynamic>;
    final one = await board(tester, cafeWith(changed: {'question': rich, 'overall': {...cafeWith()['overall'] as Map<String, dynamic>, 'would_run': 3}}), const Size(1440, 1300));
    await tester.hitWords('Run 3 steps');
    final folder = rich['folder'] as String, row = ((rich['rows'] as List).firstWhere((row) => row['is_command'] == true) as Map)['words'] as List;
    final command = [for (final word in row) word['text']].join(' ');
    expect(await take(tester, folder, command), allOf(startsWith('$folder\n'), endsWith(command)));
    // The keys still scroll it and leave it.
    await tester.keyOf(LogicalKeyboardKey.escape);
    expect(one.core.sent, isEmpty);
    expect(find.text('Allow'), findsNothing);
    await one.close();
  });

  testWidgets('the lines of a step in the project file', (tester) async {
    final one = await board(tester);
    one.core.answer = (path, _) => path.endsWith('/section') ? {'file': 'cakrawala.toml', 'line': 12, 'text': '[steps.daily]\nsql = "daily.sql"\n'} : null;
    await tester.clickCard('daily');
    await tester.hit(tab('Setup'));
    await tester.ensureVisible(find.textContaining('Show in', findRichText: true));
    await tester.pump();
    await tester.hit(words('Show in'));
    await tester.ensureVisible(find.textContaining('[steps.daily]', findRichText: true));
    await tester.pump();
    expect(await take(tester, 'cakrawala.toml:12', '[steps.daily]'), 'cakrawala.toml:12\n[steps.daily]\nsql = "daily.sql"');
    await one.close();
  });

  testWidgets('the runs of the history, and a click still opens one', (tester) async {
    final one = await board(tester);
    await tester.hit(tab('History'));
    final time = find.textContaining(':41', findRichText: true).hitTestable();
    await mark(tester, words('27 December'), time.last);
    await copy(tester);
    expect(copied(), allOf(contains('\n'), contains('15:41')));
    // A drag that begins on a run is still a press on it, as in the page.
    final hand = await tester.startGesture(tester.getCenter(find.ancestor(of: time.last, matching: find.byType(Press)).first), kind: PointerDeviceKind.mouse);
    await hand.moveBy(const Offset(5, 0));
    await hand.up();
    await settle(tester);
    expect(one.core.looked, contains(endsWith('/history/1')));
    expect(await take(tester, 'You are looking at'), startsWith('You are looking at 15:41'));
    await one.close();
  });

  testWidgets('what the other tabs say', (tester) async {
    final one = await board(tester);
    await tester.hit(tab('Proposals'));
    expect(await take(tester, 'No proposal is waiting'), startsWith('No proposal is waiting. An agent works on a copy'));
    await one.close();
  });

  testWidgets('nothing of the canvas or the tabs is marked', (tester) async {
    final one = await board(tester);
    final all = find.byWidgetPredicate((one) => one is RichText && one.selectionRegistrar != null);
    expect(find.descendant(of: find.byType(Canvas), matching: all), findsNothing);
    expect(find.descendant(of: find.byType(tabs.Tab), matching: all), findsNothing);
    expect(all, findsWidgets);
    await one.close();
  });
}
