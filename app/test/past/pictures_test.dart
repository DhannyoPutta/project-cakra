// Pictures of the screens about earlier runs, questions and proposals, for looking at them beside
// those of the web page. It also finds what does not fit into its room.

import 'package:cakrawala_app/asking.dart';
import 'package:cakrawala_app/core/door.dart';
import 'package:cakrawala_app/history/history.dart';
import 'package:cakrawala_app/history/history_tab.dart';
import 'package:cakrawala_app/history/then.dart';
import 'package:cakrawala_app/history/top.dart';
import 'package:cakrawala_app/look/wear.dart';
import 'package:cakrawala_app/parts/button.dart';
import 'package:cakrawala_app/proposals/proposals.dart';
import 'package:cakrawala_app/proposals/proposals_tab.dart';
import 'package:cakrawala_app/runs.dart';
import 'package:cakrawala_app/state.dart';
import 'package:flutter/widgets.dart';
import 'package:flutter_test/flutter_test.dart';

import '../see.dart';
import 'said.dart';

Widget _picture(BuildContext context, ({String step, String? result, String what, String about}) picture) =>
    Semantics(label: picture.about, child: AspectRatio(aspectRatio: 2, child: ColoredBox(color: Look.of(context).colours.soft)));

void main() {
  /// One in the dark and one in the light theme, or only the first.
  void picture(String name, double wide, double high, Future<Widget> Function(WidgetTester tester, Json all) widget, {bool isBoth = false, bool isLow = false, Future<void> Function(WidgetTester tester)? then}) {
    for (final theme in [if (isBoth) 'light', 'dark']) {
      testWidgets('$name, $theme', (tester) async {
        final shown = await widget(tester, allSaid());
        await show(tester, shown is TabBody ? shown : InPage(size: Size(wide, high), isLow: isLow, child: shown), size: Size(wide + 40, high + 40), theme: theme);
        await tester.pump(const Duration(milliseconds: 700));
        await then?.call(tester);
        await tester.pumpAndSettle();
        await see(tester, '$name-$theme');
      });
    }
  }

  Widget asking(Open open) => Asking(open: open, onAllow: (_) {}, onAnswer: (_, _) {}, onLeave: () {});
  FirstQuestion questionIn(Json all, String name) => FirstQuestion(all[name] as Json);
  picture('ask', 900, 460, isBoth: true, (_, all) async => asking(FirstOpen(questionIn(all, 'rich'), null)));
  picture('ask-changed', 520, 560, isBoth: true, (_, all) async => asking(FirstOpen(questionIn(all, 'rich'), 'answered')));
  picture('ask-real', 900, 360, isBoth: true, (_, all) async => asking(FirstOpen(questionIn(all, 'question'), null)));
  picture('heavy', 700, 200, (_, all) async => asking(HeavyOpen(Asks(all['heavy'] as Json))));
  picture('alone', 700, 200, (_, all) async => asking(HeavyOpen(Asks({...all['heavy'] as Json, 'has_rest': false}))));
  picture('trouble', 700, 160, (_, all) async => asking(const TroubleOpen('The code of daily is not saved yet, so nothing ran. Its Code tab says why.')));

  Future<Widget> history(Json all, Size size, {Json changed = const {}, String? compared, Pair? pair, int? then}) async {
    final bed = bedWith({...all, 'compare': ?all[compared], 'then': {...all['then'] as Json, 'past': {'id': ?then}}});
    final history = historyOf(bed);
    if (then != null) await history.look(then);
    history.compare(pair);
    return TabBody(server: bed.server, size: size, child: HistoryTab(history: history, state: Project({...all['offerState'] as Json, ...changed}), pictureOf: _picture));
  }

  const run = {'run': {'is_light': false}}, pair = (one: 11, other: null);
  picture('runs', 900, 480, isBoth: true, (_, all) => history(all, const Size(900, 480), changed: run, then: 11));
  picture('runs-narrow', 500, 640, (_, all) => history(all, const Size(500, 640), then: 11));
  picture('limit', 900, 560, (_, all) async {
    final bed = bedWith(all, answer: (asked) => asked.path.endsWith('/limit') ? throw const Refusal('trouble', '`much` is no size such as 20 GB') : null);
    return TabBody(server: bed.server, size: const Size(900, 560), child: HistoryTab(history: historyOf(bed), state: Project(all['offerState'] as Json), pictureOf: _picture));
  }, then: (tester) async {
    await tester.tap(find.text('Change the limit'));
    await tester.pump();
    await tester.tap(find.text('Set the limit'));
  });
  picture('compare', 1000, 420, isBoth: true, (_, all) => history(all, const Size(1000, 420), pair: pair));
  picture('compare-narrow', 520, 760, (_, all) => history(all, const Size(520, 760), pair: pair));
  picture('tables', 1000, 560, (_, all) => history(all, const Size(1000, 560), compared: 'tables', pair: pair));
  picture('same', 700, 160, (_, all) => history(all, const Size(700, 160), compared: 'same', pair: pair));

  Future<Widget> top(Json all, {bool isAsked = false, bool isEmpty = false}) async {
    final history = historyOf(bedWith({...all, 'back': {...all['back'] as Json, if (isEmpty) 'is_empty': true}}));
    await history.look(1);
    if (isAsked) await history.ask();
    return isAsked ? AskBack(history: history) : PastLine(history: history, onCompare: () {});
  }

  picture('top', 900, 60, isLow: true, (_, all) => top(all));
  picture('top-narrow', 460, 100, isLow: true, (_, all) => top(all));
  picture('back', 700, 300, (_, all) => top(all, isAsked: true));
  picture('back-empty', 700, 200, (_, all) => top(all, isAsked: true, isEmpty: true));
  picture('views', 700, 300, (_, all) async => TabBody(
    server: bedWith(all).server, size: const Size(700, 300),
    child: ViewsThen(state: Then({...all['then'] as Json, 'views': (all['offerState'] as Json)['views']}), cardOf: wordsOnCard),
  ));

  Future<Widget> offer(WidgetTester tester, Json all, Size size, {String pick = 'robust', String? robust, bool isOne = false, bool isRefused = false, bool isOther = false, bool isDone = false}) async {
    final offers = all['offers'] as Json, waiting = offers['all'] as List;
    final bed = bedWith({...all, 'robust': all[robust ?? 'robust'], 'taken': {...all['taken'] as Json, 'earlier': all['earlier'], 'is_other': true}});
    final proposing = proposingOf(bed, {...offers, if (isOne) 'all': [waiting[1]]});
    proposing.pick(pick);
    if (isRefused) proposing.setWhy(pick, '');
    if (isOther) proposing.look(Waiting({'name': 'robust', 'id': 'old'}));
    if (isDone) {
      await proposing.take(About(all['robust'] as Json), proposing.what);
    }
    return TabBody(server: bed.server, size: size, child: ProposalsTab(proposing: proposing, state: Project(all['offerState'] as Json), cardOf: wordsOnCard));
  }

  picture('lines', 900, 160, isLow: true, (_, all) async => Column(mainAxisSize: MainAxisSize.min, spacing: 12, children: [
    ProposalsLine(Proposals(all['offers'] as Json).all, onLook: () {}), Halves(listOf(all['halves'], Half.new)),
  ]));
  picture('robust', 1000, 760, isBoth: true, (tester, all) => offer(tester, all, const Size(1000, 760)));
  picture('most', 1000, 1300, (tester, all) => offer(tester, all, const Size(1000, 1300), robust: 'most', isOne: true));
  picture('louder', 1000, 1500, (tester, all) => offer(tester, all, const Size(1000, 1500), pick: 'louder'));
  picture('narrow', 500, 1300, (tester, all) => offer(tester, all, const Size(500, 1300), robust: 'most'));
  picture('refuse', 900, 760, (tester, all) => offer(tester, all, const Size(900, 760), isRefused: true), then: (tester) => tester.ensureVisible(find.widgetWithText(Button, 'Refuse it')));
  picture('other', 900, 700, (tester, all) => offer(tester, all, const Size(900, 700), isOther: true));
  picture('done', 900, 700, (tester, all) => offer(tester, all, const Size(900, 700), isDone: true));
}
