import 'package:cakrawala_app/core/door.dart';
import 'package:cakrawala_app/parts/flow.dart';
import 'package:cakrawala_app/state.dart';
import 'package:cakrawala_app/views/choosing.dart';
import 'package:cakrawala_app/views/viewing.dart';
import 'package:cakrawala_app/views/views.dart' show View;
import 'package:cakrawala_app/views/views_tab.dart';
import 'package:flutter/widgets.dart' hide View;
import 'package:flutter_test/flutter_test.dart';

import '../see.dart';
import 'around.dart';
import 'told.dart';

/// The tab, with a core that takes every change. What it took stands in `core.sent`.
class Tab {
  Tab([Project? state]) : state = state ?? Told.state() {
    core.answer = (path, body) => path == '/views' ? answer?.call(body! as Json) ?? {'view': (body! as Json)['view'] ?? 'mine'} : null;
    viewing = Viewing(core.server, listOf(this.state.views, View.new), say: said.add);
  }
  final core = Told();
  final said = <String>[];
  Json Function(Json change)? answer;
  Project state;
  late final Viewing viewing;

  List<Json> get changes => [for (final (:path, :body) in core.sent) if (path == '/views') body! as Json];

  Future<void> put_(WidgetTester tester, {Size size = const Size(1100, 1200), String theme = 'dark'}) =>
      put(tester, core, Views(viewing: viewing, state: state, chosen: null, parts: parts), size: size, theme: theme);

  /// The files say something else now.
  Future<void> become(WidgetTester tester, List<Json> views) async {
    state = Told.state({'views': views});
    viewing.views = listOf(state.views, View.new);
    await put_(tester);
  }
}

List<Json> views() => Told.state().views;
Finder card(String label) => find.bySemanticsLabel(label);

void main() {
  testWidgets('a view shows results, and a mistake only on its card', (tester) async {
    final hold = tester.ensureSemantics(), tab = Tab();
    await tab.put_(tester);
    final words = wordsIn(tester);
    for (final has in [
      'Cups sold', '4918', 'in all days together', 'chart of Cups sold', '3 rows', 'Line 21: there is no step totl. Did you mean total?',
      'Line 27: daily has no column cupps. Did you mean cups?', 'Nothing else is affected. The other cards stay.', 'chart of By product',
    ]) {
      expect(words, contains(has));
    }
    await see(tester, 'views');
    await tab.put_(tester, theme: 'light');
    await see(tester, 'views-light');
    await tab.put_(tester, size: const Size(420, 1200));
    await see(tester, 'views-narrow');
    hold.dispose();
  });

  testWidgets('a card is made, and nothing typed is lost on the way', (tester) async {
    final hold = tester.ensureSemantics(), tab = Tab();
    await tab.put_(tester);
    await tap(tester, press('+ View'));
    await tester.enterText(find.byType(EditableText), 'Mine');
    await tester.sendKeyEvent(LogicalKeyboardKey.enter);
    await settle(tester);
    expect(tab.changes.single, {'do': 'add_view', 'title': 'Mine'});
    await tab.become(tester, [...views(), {'name': 'mine', 'title': 'Mine', 'version': 'v', 'mistake': null, 'cards': <Json>[]}]);
    expect(wordsIn(tester), contains('This view is empty. Press + Card to put something on it.'));

    await tap(tester, press('+ Card'));
    // The title waits for words.
    tester.testTextInput.enterText('Cups');
    await settle(tester);
    expect(wordsIn(tester), contains('What you choose shows here.'));
    await tap(tester, press('+ Line, bars, points or band'));
    // It begins with time and the first number, and shows at once.
    expect(wordsIn(tester), contains('chart of Cups'));
    await see(tester, 'form');
    expect(tab.viewing.draft!.shows.json['across'], 'date');

    // Another tab, and back.
    await put(tester, tab.core, const SizedBox());
    await tab.put_(tester);
    expect(tab.viewing.draft!.shows.title, 'Cups');
    expect(find.text('Cups'), findsWidgets);
    await tap(tester, press('Add card'));
    final sent = tab.changes.last;
    expect([sent['do'], sent['view']], ['add_card', 'mine']);
    expect((sent['shows'] as Json)['title'], 'Cups');
    expect((sent['shows'] as Json)['across'], 'date');
    expect(((sent['shows'] as Json)['draw'] as List).single, containsPair('columns', ['cups']));
    expect(press('Add card'), findsNothing);
    hold.dispose();
  });

  testWidgets('a card is changed, or deleted after a question', (tester) async {
    final hold = tester.ensureSemantics(), tab = Tab();
    await tab.put_(tester);
    await tap(tester, find.bySemanticsLabel(RegExp('More about the card Cups sold')).first);
    await see(tester, 'views-menu');
    await tap(tester, press('Change'));
    await see(tester, 'form-change');
    tester.testTextInput.enterText('Cups!');
    await settle(tester);
    await tap(tester, press('Save card'));
    expect([tab.changes.last['do'], tab.changes.last['at'], (tab.changes.last['shows'] as Json)['title']], ['set_card', 0, 'Cups!']);
    // What stays the same is sent as it is in the file.
    expect((tab.changes.last['shows'] as Json)['value'], 'total');

    await tap(tester, find.bySemanticsLabel(RegExp('More about the card Cups sold')).first);
    await tap(tester, press('Delete'));
    expect(wordsIn(tester), contains('Delete this card?'));
    await see(tester, 'views-delete');
    await tap(tester, press('Delete').last);
    expect([tab.changes.last['do'], tab.changes.last['at']], ['delete_card', 0]);
    hold.dispose();
  });

  testWidgets('the question goes away when another card stands there', (tester) async {
    final hold = tester.ensureSemantics(), tab = Tab();
    await tab.put_(tester);
    await tap(tester, find.bySemanticsLabel(RegExp('More about the card Cups sold')).first);
    await tap(tester, press('Delete'));
    expect(wordsIn(tester), contains('Delete this card?'));
    final all = views();
    (all.first['cards'] as List).insert(0, {...(all.first['cards'] as List)[1] as Json, 'title': 'New'});
    await tab.become(tester, all);
    expect(wordsIn(tester), contains('New'));
    expect(wordsIn(tester), isNot(contains('Delete this card?')));
    hold.dispose();
  });

  testWidgets('why the core does not save it is said, and what was written stays', (tester) async {
    final hold = tester.ensureSemantics(), tab = Tab()..answer = (_) => throw const Refusal('changed', 'the file changed in the meantime');
    await tab.put_(tester);
    await tap(tester, find.bySemanticsLabel(RegExp('More about the card Days')).first);
    await tap(tester, press('Change'));
    await tap(tester, press('Save card'));
    expect(wordsIn(tester), contains('the file changed in the meantime.'));
    await tap(tester, press('Cancel'));
    expect(wordsIn(tester), contains('4918'));
    hold.dispose();
  });

  testWidgets('a ready-made part is found by a word, and its settings are saved', (tester) async {
    final hold = tester.ensureSemantics(), tab = Tab();
    await tab.put_(tester);
    await tap(tester, press('+ Card'));
    await tap(tester, press('+ Ready-made chart or table'));
    await see(tester, 'parts');
    expect(find.byType(Tile).evaluate().length, greaterThan(30));
    tester.testTextInput.enterText('histogram');
    await settle(tester);
    expect(tester.widgetList<Tile>(find.byType(Tile)).first.part.name, 'histogram');
    expect(find.byType(Tile).evaluate().length, lessThan(6));
    await tester.sendKeyEvent(LogicalKeyboardKey.enter);
    await settle(tester);
    // The columns come by themselves, and the chart shows at once.
    expect(wordsIn(tester), contains('chart of '));
    await see(tester, 'part-settings');
    final bins = find.descendant(of: find.bySemanticsLabel('Bars'), matching: find.byType(EditableText));
    await tester.enterText(bins, '4');
    await settle(tester);
    await tap(tester, press('Another part'));
    expect(tester.widgetList<Tile>(find.byType(Tile)).where((one) => one.isOn ?? false).map((one) => one.part.name), ['histogram']);
    await tester.sendKeyEvent(LogicalKeyboardKey.escape);
    await settle(tester);
    expect(find.text('4'), findsOneWidget);
    await tap(tester, press('Add card'));
    final show = (tab.changes.last['shows'] as Json)['show'] as Json;
    expect(show['part'], 'histogram');
    expect(show['settings'], containsPair('bins', 4));
    hold.dispose();
  });

  testWidgets('the views stand in a list, and an empty one can be deleted', (tester) async {
    final hold = tester.ensureSemantics(), tab = Tab();
    tab.viewing.pick('zero');
    await tab.put_(tester);
    expect(wordsIn(tester), contains('This view is empty.'));
    await see(tester, 'views-empty');
    await tap(tester, press('Delete this view'));
    expect(tab.changes.single, containsPair('do', 'delete_view'));
    hold.dispose();
  });

  testWidgets('without a view one can make the first, and a file with a mistake says how to correct it', (tester) async {
    final hold = tester.ensureSemantics(), tab = Tab(Told.state({'views': <Json>[]}));
    await tab.put_(tester);
    expect(wordsIn(tester), contains('A view is a page that explains your results, with charts, large values and a few words.'));
    await tap(tester, press('+ New view'));
    await see(tester, 'views-none');
    await tester.sendKeyEvent(LogicalKeyboardKey.escape);
    await settle(tester);
    expect(press('+ New view'), findsOneWidget);
    final broken = {...views().first, 'mistake': {'line': 3, 'message': 'this is no `toml`'}, 'cards': <Json>[]};
    await tab.become(tester, [broken]);
    expect(wordsIn(tester), contains('Correct it in views/week.toml. It shows here as soon as the file is saved.'));
    expect(press('+ Card'), findsNothing);
    hold.dispose();
  });

  testWidgets('a card is saved as a picture, a drawing and its numbers', (tester) async {
    final hold = tester.ensureSemantics(), tab = Tab();
    await tab.put_(tester);
    for (final way in ['Save as drawing (SVG)', 'Save its numbers (CSV)']) {
      await tap(tester, find.bySemanticsLabel(RegExp('More about the card Cups sold')).first);
      await tap(tester, press(way));
    }
    expect(kept.names, ['cups-sold.svg', 'cups-sold.csv']);
    hold.dispose();
  });

  testWidgets('what does not fit goes to the next line, and what grows takes the rest', (tester) async {
    Widget box(double wide, [double high = 30]) => SizedBox(width: wide, height: high);
    await show(tester, Align(alignment: Alignment.topLeft, child: SizedBox(width: 300, child: InLines(children: [
      box(100), Grows(key: const Key('grows'), most: 150, child: box(0)), box(120, 50), const Whole(key: Key('whole'), child: SizedBox(height: 10)),
    ]))));
    Rect at(String key) => tester.getRect(find.byKey(Key(key)));
    expect(at('grows').width, 150);
    expect(at('whole').width, 300);
    await show(tester, Align(alignment: Alignment.topLeft, child: SizedBox(width: 640, child: InColumns(least: 150, gap: 10, children: [
      for (final high in [10.0, 40.0, 20.0, 5.0, 60.0]) SizedBox(key: Key('$high'), height: high),
    ]))));
    expect([at('10.0').width, at('10.0').height, at('60.0').top - at('10.0').top], [152.5, 40, 50]);
    // One alone does not get wider than it says anything.
    await show(tester, Align(alignment: Alignment.topLeft, child: SizedBox(width: 640, child: InColumns(least: 150, most: 400, children: [box(0)]))));
    expect(tester.getSize(find.descendant(of: find.byType(InColumns), matching: find.byType(SizedBox))).width, 400);
  });
}
