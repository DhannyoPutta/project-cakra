import 'package:cakrawala_app/canvas/canvas.dart';
import 'package:cakrawala_app/canvas/cards.dart';
import 'package:cakrawala_app/charts/chart_face.dart';
import 'package:cakrawala_app/charts/charts.dart';
import 'package:cakrawala_app/charts/new_chart.dart';
import 'package:cakrawala_app/core/door.dart';
import 'package:cakrawala_app/parts/above.dart';
import 'package:cakrawala_app/state.dart';
import 'package:cakrawala_app/views/choosing.dart';
import 'package:cakrawala_app/views/making.dart';
import 'package:cakrawala_app/views/views.dart' show Show, View;
import 'package:flutter/widgets.dart' hide Canvas, View;
import 'package:flutter_test/flutter_test.dart';

import '../see.dart';
import 'around.dart';
import 'told.dart';

List<View> charts([Project? state]) => listOf((state ?? Told.state()).json['charts'], View.new);

/// A canvas with only the charts, as high as they say.
class _Bed extends StatefulWidget {
  const _Bed({required this.state, this.acts});
  final Project state;
  final ChartActs? acts;

  @override
  State<_Bed> createState() => _BedState();
}

class _BedState extends State<_Bed> {
  final heights = <String, double>{};
  String? chosen;

  @override
  Widget build(BuildContext context) {
    final all = charts(widget.state), cards = cardsOfCharts(all, const [], heights);
    return Canvas(
      cards: cards, wires: const <Wire>[], places: {for (final (i, one) in cards.indexed) one.name: Offset(20.0 + 340 * (i % 3), 20)}, chosen: chosen,
      onChoose: (name) => setState(() => chosen = name), isSnapping: true, onSnap: (_) {}, tidyWords: 'Tidy up', onTidy: () {},
      face: (context, card) => ChartFace(
        chart: all.firstWhere((one) => idOf(one.name) == card.name), title: card.kind, state: widget.state, parts: parts, acts: widget.acts,
        onHeight: (id, pixels) => setState(() => heights[id] = heightFor(pixels)),
      ),
    );
  }
}

late _BedState bed;

Future<void> putCharts(WidgetTester tester, Told core, {Project? state, ChartActs? acts, String theme = 'dark'}) async {
  await put(tester, core, _Bed(state: state ?? Told.state(), acts: acts), size: const Size(1100, 500), scrolls: false, theme: theme);
  bed = tester.state(find.byType(_Bed));
}

ChartActs acts({ValueChanged<View>? change, ValueChanged<View>? delete}) => (onChange: change ?? (_) {}, onDelete: delete ?? (_) {}, isSending: false);
Finder dots(String title) => find.bySemanticsLabel(RegExp('the chart $title')).first;

void main() {
  testWidgets('a chart says how high it is, and what is wrong with it', (tester) async {
    final hold = tester.ensureSemantics(), core = Told();
    await putCharts(tester, core, acts: acts());
    // 170 of the figure, 20 of the title, and what is around them.
    expect(bed.heights['chart-daily'], 220);
    final words = wordsIn(tester);
    for (final has in ['Cups each day', 'chart of Cups each day', 'Products', 'Line 2: there is no step totl. Did you mean total?']) {
      expect(words, contains(has));
    }
    // It only looks, and starts nothing.
    expect([for (final one in core.sent) one.path], ['/figure']);
    await see(tester, 'charts');
    await putCharts(tester, core, acts: acts(), theme: 'light');
    await see(tester, 'charts-light');
    hold.dispose();
  });

  testWidgets('one can change or delete it, and the question moves nothing', (tester) async {
    final hold = tester.ensureSemantics(), core = Told(), changed = <String>[], deleted = <String>[];
    await putCharts(tester, core, acts: acts(change: (chart) => changed.add(chart.name), delete: (chart) => deleted.add(chart.name)));
    await tap(tester, dots('Products'));
    await tap(tester, press('Change'));
    expect(changed, ['products']);
    final before = {...bed.heights};
    await tap(tester, dots('Products'));
    await tap(tester, press('Delete'));
    await see(tester, 'charts-delete');
    expect(bed.heights, before);
    await tap(tester, press('Delete').last);
    expect(deleted, ['products']);
    // One with a mistake can only be deleted.
    await tap(tester, dots('Not there'));
    expect([press('Change').evaluate().length, press('Delete').evaluate().length], [0, 1]);
    hold.dispose();
  });

  testWidgets('without what one can do, such as in an earlier run, one can only look', (tester) async {
    final hold = tester.ensureSemantics();
    await putCharts(tester, Told());
    expect(find.bySemanticsLabel(RegExp('More about')), findsNothing);
    expect(wordsIn(tester), contains('chart of Products'));
    // Nobody could read this file, so nothing can be done with it.
    final all = Told.state().json['charts'] as List;
    await putCharts(tester, Told(), acts: acts(), state: Told.state({'charts': [{...all.first as Json, 'version': ''}]}));
    expect(find.bySemanticsLabel(RegExp('More about')), findsNothing);
    hold.dispose();
  });

  testWidgets('far away a chart has the same height, and no small words', (tester) async {
    final hold = tester.ensureSemantics(), core = Told();
    await putCharts(tester, core, acts: acts());
    final before = {...bed.heights};
    for (var i = 0; i < 4; i++) {
      await tap(tester, find.bySemanticsLabel('Smaller'));
    }
    await tester.pumpAndSettle();
    await see(tester, 'charts-far');
    expect(bed.heights, before);
    expect(find.text('has a mistake'), findsOneWidget);
    expect(find.semantics.byLabel(RegExp('More about')), findsNothing);
    hold.dispose();
  });

  testWidgets('a chart that breaks shows nothing worse than itself', (tester) async {
    final hold = tester.ensureSemantics(), core = Told()..answer = (path, _) => path == '/figure' ? <String, dynamic>{} : null;
    await putCharts(tester, core, acts: acts());
    expect(wordsIn(tester), contains('chart of Cups each day'));
    expect(dots('Products'), findsOneWidget);
    hold.dispose();
  });

  final kinds = <PartKind>[];
  setUpAll(() async => kinds.addAll([for (final one in await Told().get('/api/parts') as List) PartKind(one)]));

  /// In the menu of the canvas.
  Future<({List<Json> added, List<Show> asked})> putNew(WidgetTester tester, Told core, {String? from, String? chosen, Project? state, String? why, String theme = 'dark', double high = 560}) async {
    final added = <Json>[], asked = <Show>[];
    await put(tester, core, Align(alignment: Alignment.topLeft, child: ConstrainedBox(constraints: BoxConstraints(minWidth: 420, maxWidth: 420, maxHeight: high), child: Raised(child: Padding(
      padding: const EdgeInsets.all(12),
      child: NewChart(from: from, chosen: chosen, parts: kinds, state: state ?? Told.state(), onAsk: asked.add, onAdd: (fields) async {
        added.add(fields);
        return why;
      }),
    )))), size: Size(500, high), theme: theme);
    return (added: added, asked: asked);
  }

  testWidgets('one press on a chart takes it, with columns that fit', (tester) async {
    final hold = tester.ensureSemantics();
    final (:added, asked: _) = await putNew(tester, Told(), from: 'daily');
    await see(tester, 'new-chart');
    // A column with days, so first of all a line over time.
    expect(tester.widgetList<Tile>(find.byType(Tile)).first.part.name, 'line_chart');
    await tap(tester, find.byType(Tile).first);
    expect(added.single['show'], {'part': 'line_chart', 'settings': {'from': 'daily', 'across': 'date', 'of': 'cups'}});
    hold.dispose();
  });

  testWidgets('on a low board only the list of charts gets shorter', (tester) async {
    await putNew(tester, Told(), from: 'daily', high: 260);
    expect(tester.takeException(), null);
    expect(tester.getSize(find.byType(Raised)).height, 260);
    expect(tester.getRect(find.textContaining('It takes columns that fit')).bottom, lessThanOrEqualTo(tester.getRect(find.byType(Raised)).bottom - 12));
  });

  testWidgets('Enter takes the chart of the words as they are typed, not as they are drawn', (tester) async {
    final (:added, :asked) = await putNew(tester, Told(), from: 'daily');
    tester.testTextInput.enterText('spread');
    await tester.sendKeyEvent(LogicalKeyboardKey.enter);
    await settle(tester);
    expect([for (final one in added) (one['show'] as Map)['part'], for (final one in asked) one.part], isNot(['line_chart']));
    expect(added.length + asked.length, 1);
  });

  testWidgets('without a wire one chooses the result, and a word finds a chart', (tester) async {
    final hold = tester.ensureSemantics();
    final (:added, asked: _) = await putNew(tester, Told(), chosen: 'products', theme: 'light');
    await see(tester, 'new-chart-light');
    expect(find.text('products'), findsOneWidget);
    // What cannot be drawn has a pale picture, and a name that one can read.
    final off = find.byWidgetPredicate((one) => one is Tile && one.isOff).first;
    expect(find.descendant(of: off, matching: find.descendant(of: find.byType(Opacity), matching: find.byType(Text))), findsNothing);
    expect(find.descendant(of: off, matching: find.byType(Opacity)), findsOneWidget);
    tester.testTextInput.enterText('spread');
    await settle(tester);
    expect(tester.widgetList<Tile>(find.byType(Tile)).first.part.name, 'histogram');
    await tester.sendKeyEvent(LogicalKeyboardKey.enter);
    await settle(tester);
    expect((added.single['show'] as Json)['part'], 'histogram');
    tester.testTextInput.enterText('nothing like this');
    await settle(tester);
    expect(wordsIn(tester), contains('No chart has these words.'));
    hold.dispose();
  });

  testWidgets('a chart that does not fit the rows goes to the form, and why it was refused is said', (tester) async {
    final hold = tester.ensureSemantics();
    final core = Told()..answer = (path, _) => path == '/figure' ? {'is': 'nothing', 'why': 'no'} : null;
    var (:added, :asked) = await putNew(tester, core, from: 'daily');
    await tap(tester, find.byType(Tile).first);
    expect([added.length, asked.single.part], [0, 'line_chart']);
    (:added, :asked) = await putNew(tester, Told(), from: 'daily', why: 'The folder `charts` cannot be written.');
    await tap(tester, find.byType(Tile).first);
    expect(wordsIn(tester), contains('The folder charts cannot be written.'));
    hold.dispose();
  });

  testWidgets('without a result it says so, and a step inside others begins with a table', (tester) async {
    final hold = tester.ensureSemantics();
    Project changed(Json fields) => Told.state({'steps': [
      for (final step in Told.state().steps!) step.name == 'daily' ? {...step.json, ...fields} : step.json,
    ]});
    final daily = Told.state().steps!.firstWhere((step) => step.name == 'daily');
    await putNew(tester, Told(), from: 'daily', state: changed({'results': [{...daily.results.first.json, 'is_there': false, 'is_old': false}]}));
    expect(wordsIn(tester), contains('No result yet. Its columns are known when it ran, and then you can add a chart.'));
    final (:added, asked: _) = await putNew(tester, Told(), from: 'daily', state: changed({'standing': {...daily.standing.json, 'is': 'inside'}}));
    expect(wordsIn(tester), contains('daily runs inside other steps, so its columns are not known yet.'));
    await tap(tester, press('Add the table'));
    expect(added, [{'table': 'daily', 'rows': 5}]);
    await putNew(tester, Told(), state: Told.state({'steps': <Json>[]}));
    expect(wordsIn(tester), contains('There is no table or image to draw yet. Add data or a step first.'));
    hold.dispose();
  });
}
