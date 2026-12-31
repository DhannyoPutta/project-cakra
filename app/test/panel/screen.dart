// The cards and the areas next to them, as the main screen puts them together. The core and what
// other parts of the app show are made up.

import 'dart:async';

import 'package:cakrawala_app/change.dart';
import 'package:cakrawala_app/code/edits.dart';
import 'package:cakrawala_app/core/door.dart';
import 'package:cakrawala_app/core/here.dart';
import 'package:cakrawala_app/core/server.dart';
import 'package:cakrawala_app/giving/giving.dart';
import 'package:cakrawala_app/look/wear.dart';
import 'package:cakrawala_app/panel/areas.dart';
import 'package:cakrawala_app/panel/arranging.dart';
import 'package:cakrawala_app/panel/results.dart';
import 'package:cakrawala_app/panel/room.dart';
import 'package:cakrawala_app/panel/seen.dart';
import 'package:cakrawala_app/panel/step_panel.dart';
import 'package:cakrawala_app/parts/field.dart';
import 'package:cakrawala_app/parts/press.dart';
import 'package:cakrawala_app/parts/scrolled.dart';
import 'package:cakrawala_app/parts/tabs.dart';
import 'package:cakrawala_app/parts/toast.dart';
import 'package:cakrawala_app/state.dart';
import 'package:flutter/widgets.dart';
import 'package:flutter_test/flutter_test.dart';

import '../cafe.dart';
import '../made_up.dart';
import '../see.dart';

/// Two rows, and a few words for the rest.
Object? usualAnswer(Asked asked) => asked.path.contains('/rows')
    ? rowsOf([('day', 'DATE'), ('cups', 'BIGINT')], [['2026-01-01', '4000'], ['2026-01-02', null]])
    : {'text': 'So it is.', 'when': 'today 10:00', 'has_more': false, 'instead': null, 'file': 'cakrawala.toml', 'line': 3};

/// All tabs in one row below the cards, as somebody put them there.
final below = Part.split('column', [Part.cards(), Part.tabs(tabs)], const [6, 4]);

/// A project that somebody looks at.
class Screen {
  Screen({Project? state, this.step = 'daily', FutureOr<Object?> Function(Asked asked)? answer, Arrangement? first, this.runThis})
      : state = state ?? cafeState() {
    final (one, other) = madeUp(answer ?? usualAnswer);
    server = one;
    door = other;
    arranging = Arranging(door, first ?? Arrangement.of(below, isHidden: false));
    changes = Changes(server, save: (_) async => null, forget: (_) {}, onGone: (_, _) {});
    edits = Edits(server, 'code');
    telling = Edits(server, 'story');
    giving = Giving(toasts);
  }

  Project state;
  String? step;
  late final Server server;
  late final MadeUp door;
  late final Arranging arranging;
  late final Changes changes;
  late final Edits edits, telling;
  final toasts = Toasts();
  late final Giving giving;
  RunThis runThis;
  Widget? question;
  OpenTabs open = (picked: const [], before: const []);

  /// Which steps and tabs were asked for, and which values.
  final opened = <String>[], turned = <String>[];

  /// How often each area was built.
  int built = 0;

  int times = 1;
  Seen? get seen {
    final own = state.steps?.where((one) => one.name == step).firstOrNull;
    return own == null ? null : Seen.of(own, times: '$times', timesOfCode: times);
  }

  List<String> get order => orderOf(open, isFailed: seen?.standing.is_ == 'failed');

  void pick(String tab, [List<String>? tabs]) => open = picking(open, tab, tabs ?? tabsWith(arranging.areas, tab));

  void dispose() {
    arranging.dispose();
    changes.dispose();
    edits.dispose();
    telling.dispose();
    giving.dispose();
    toasts.dispose();
  }
}

class ScreenView extends StatefulWidget {
  const ScreenView(this.of, {super.key, this.padding = EdgeInsets.zero});
  final Screen of;
  final EdgeInsets padding;

  @override
  State<ScreenView> createState() => ScreenViewState();
}

class ScreenViewState extends State<ScreenView> {
  void again([VoidCallback? how]) => setState(() => how?.call());

  Widget _said(String words) => Scrolled.one(Builder(builder: (context) => Text(words, style: Look.of(context).words())));

  @override
  Widget build(BuildContext context) {
    final of = widget.of, colours = Look.of(context).colours;
    return Here(server: of.server, child: CanGive(giving: of.giving, child: ColoredBox(color: colours.page, child: Padding(padding: widget.padding, child: Areas(
      arranging: of.arranging, question: of.question, openOf: (tabs) => shownIn(of.seen, tabs, of.order).tab, onMoved: (tab) => again(() => of.pick(tab)),
      cards: Container(key: const ValueKey('the cards'), decoration: BoxDecoration(color: colours.panel, borderRadius: BorderRadius.circular(8))),
      area: (bar) {
        of.built += 1;
        return StepPanel(
          step: of.seen, state: of.state, runThis: of.runThis, bar: bar, order: of.order, pick: (tab, tabs) => again(() => of.pick(tab, tabs)),
          changes: of.changes,
          turn: (step, name, value) => of.turned.add('$step $name $value'), open: (step, tab) => of.opened.add('$step $tab'), edits: of.edits,
          telling: of.telling,
          others: Others(
            code: (step) => _Typed('Code of ${step.name}'), story: (step) => _said('The story of ${step.name}.'), scratchpad: (_) => _said('The scratchpad.'),
            views: (_) => _said('The views.'), history: (_) => _said('The runs.'), proposals: (_) => _said('The proposals.'),
            terminal: (onLeave) => _said('The terminal.'), page: (step, result) => _said('A page: ${result.name} of ${step.name}'),
          ),
        );
      },
    )))));
  }
}

/// Remembers what was typed, as long as it is there.
class _Typed extends StatefulWidget {
  const _Typed(this.words);
  final String words;

  @override
  State<_Typed> createState() => _TypedState();
}

class _TypedState extends State<_Typed> {
  var _text = '';

  @override
  Widget build(BuildContext context) => TextField(words: widget.words, value: _text, onType: (text) => setState(() => _text = text));
}

/// Shows it, as large as the room of the page is in a window of 1440 by 900.
Future<ScreenViewState> showScreen(WidgetTester tester, Screen screen,
    {Size size = const Size(1408, 642), String theme = 'dark', EdgeInsets padding = EdgeInsets.zero}) async {
  addTearDown(screen.dispose);
  await show(tester, ScreenView(screen, padding: padding), size: size, theme: theme);
  await tester.pump();
  return tester.state(find.byType(ScreenView));
}

Finder tabOf(String name) => find.byWidgetPredicate((one) => one is Tab && one.words == name);

/// The tabs of each area, with a star at the open one. The areas come in their order in the room.
String tabsNow(WidgetTester tester) => [
  for (final area in find.byType(StepPanel).evaluate().toList()) [
    for (final tab in tester.widgetList<Tab>(find.descendant(of: find.byElementPredicate((one) => one == area), matching: find.byType(Tab))))
      '${tab.isOn ? '*' : ''}${tab.words}',
  ].join(' '),
].join(' | ');

/// The rows of a table that the core would give.
Json rowsOf(List<(String name, String type)> columns, List<List<String?>> rows, {bool hasMore = false, int? all, int? fits, int moreColumns = 0}) => {
  'columns': [for (final (name, type) in columns) {'name': name, 'type': type}], 'more_columns': moreColumns, 'rows': rows, 'has_more': hasMore,
  'all_rows': all ?? rows.length, 'fits': fits ?? rows.length,
};

Finder press(String about) => find.byWidgetPredicate((one) => one is Press && one.about == about);
Finder field(String words) => find.byWidgetPredicate((one) => one is TextField && one.words == words);

Future<void> wait(WidgetTester tester, [int milliseconds = 300]) async {
  await tester.pump(Duration(milliseconds: milliseconds));
  await tester.pump();
  await tester.pump();
}

Future<void> tap(WidgetTester tester, Finder what) async {
  await tester.tap(what);
  await wait(tester);
}

/// Brings the keyboard to what scrolls.
Future<void> toKeys(WidgetTester tester) async {
  tester.state<ScrolledState>(find.byType(Scrolled).first).focus();
  await tester.pump();
}

/// Also in words of several colours.
Finder says(String words) => find.text(words, findRichText: true);
