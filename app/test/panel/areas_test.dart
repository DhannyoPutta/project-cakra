// Which tabs stand together, where they go and how large each area gets.

import 'dart:convert';

import 'package:cakrawala_app/panel/areas.dart';
import 'package:cakrawala_app/panel/arranging.dart';
import 'package:flutter/widgets.dart' show Offset, Rect;
import 'package:flutter_test/flutter_test.dart';

import '../made_up.dart';

const room = Rect.fromLTWH(0, 0, 1400, 712);

/// Short, to compare: the cards are `#`, a row is `[a | b]` and a column `[a / b]`.
String drawn(Part part) => part.isCards ? '#' : !part.isSplit ? part.tabs.join(' ') : '[${part.parts.map(drawn).join(part.way == 'row' ? ' | ' : ' / ')}]';

Goal into(String tab) => (at: tab, side: null);
Goal beside(String what, String side) => (at: what, side: side);

void main() {
  test('a tab goes next to an area or into its row, and what is empty goes away', () {
    final next = moved(together(), ['Code'], beside('Result', 'left'));
    expect(drawn(next), '[# / [Code | Result Setup Output Why Story Scratchpad Views History Proposals Terminal]]');
    // It joins the row at its usual place.
    final both = moved(next, ['Setup'], into('Code'));
    expect(drawn(both), '[# / [Code Setup | Result Output Why Story Scratchpad Views History Proposals Terminal]]');
    expect(drawn(moved(both, ['Code', 'Setup'], into('Why'))), drawn(together()));
    // Of the same way as the split around it, so it is one split.
    final below = moved(both, ['Terminal'], beside('cards', 'top'));
    expect(drawn(below), '[Terminal / # / [Code Setup | Result Output Why Story Scratchpad Views History Proposals]]');
    expect(below.sizes, [closeTo(1.2, 1e-9), closeTo(1.8, 1e-9), 2]);
    // All of them at once, as when the whole row is dragged.
    expect(drawn(moved(together(), tabs, beside('cards', 'right'))), '[# | ${tabs.join(' ')}]');
    // Nothing got lost in any of them.
    for (final part in [next, both, below]) {
      expect(part.tabs, unorderedEquals(tabs));
    }
  });

  test('a tab that came to the board later has a place in what was kept before', () {
    final old = Part({
      'is': 'split', 'way': 'row', 'sizes': [1, 1, 1],
      'parts': [{'is': 'tabs', 'tabs': ['Code']}, {'is': 'cards'}, {'is': 'tabs', 'tabs': ['Result', 'Why']}],
    });
    expect(drawn(whole(old)), '[Code | # | Result Setup Output Why Story Scratchpad Views History Proposals Terminal]');
    expect(drawn(whole(Part.cards())), drawn(usual()));
    final now = together();
    expect(identical(whole(now), now), isTrue);
  });

  test('everything fills the room and nothing is too small to use', () {
    final part = moved(together(), ['Code'], beside('Result', 'left'));
    final (:leaves, :edges) = laid(part, room);
    expect([for (final leaf in leaves) leaf.box], const [
      Rect.fromLTWH(0, 0, 1400, 420), Rect.fromLTWH(0, 432, 694, 280), Rect.fromLTWH(706, 432, 694, 280),
    ]);
    expect([for (final edge in edges) edge.box], const [Rect.fromLTWH(0, 420, 1400, 12), Rect.fromLTWH(694, 432, 12, 280)]);
    // Where there is little room, the least comes first.
    final small = laid(together(), const Rect.fromLTWH(0, 0, 1400, 296));
    expect([for (final leaf in small.leaves) leaf.box.height], [172, 112]);
    final tiny = laid(part, const Rect.fromLTWH(0, 0, 300, 200));
    expect(tiny.leaves.every((leaf) => leaf.box.width > 100 && leaf.box.height > 60 && leaf.box.right <= 300), isTrue);
    expect(tiny.edges.every((edge) => edge.least <= edge.size && edge.size <= edge.most), isTrue);
  });

  test('a line moves only what is on both sides of it', () {
    final part = moved(moved(together(), ['Code'], beside('Result', 'left')), ['Terminal'], beside('Result', 'right'));
    expect(drawn(part), '[# / [Code | Result Setup Output Why Story Scratchpad Views History Proposals | Terminal]]');
    List<double> widths(Part part) => [for (final leaf in laid(part, room).leaves.skip(1)) leaf.box.width];
    expect(widths(part), [688, 344, 344]);
    final first = laid(part, room).edges[1], other = resized(part, first, 500.4, room);
    expect(widths(other), [500, 532, 344]);
    expect(widths(resized(part, first, -50, room)), [220, 812, 344]);
    expect(widths(resized(part, first, 5000, room)), [812, 220, 344]);
    // And back, the way it was at first.
    expect(widths(evened(other, laid(other, room).edges[1], room)), [516, 516, 344]);
    final low = resized(together(), laid(together(), room).edges[0], 200, room);
    expect(laid(low, room).leaves[0].box.height, 200);
    final again = evened(low, laid(low, room).edges[0], room);
    expect(laid(again, room).leaves[0].box.height, 420);
  });

  test('where the pointer is decides where a tab goes', () {
    final now = laid(moved(together(), ['Code', 'Setup'], beside('Result', 'left')), room);
    ({Goal goal, Rect box})? goal(double x, double y, [List<String> tabs = const ['Code']]) => goalAt(now, tabs, Offset(x, y));
    // Into the row, and into the middle of an area.
    expect(goal(720, 440)!.goal, into('Result'));
    expect(goal(1050, 570), (goal: into('Result'), box: now.leaves[2].box));
    expect(goal(1390, 570), (goal: beside('Result', 'right'), box: const Rect.fromLTWH(1053, 432, 347, 280)));
    expect(goal(1050, 710)!.goal, beside('Result', 'bottom'));
    // Next to its own row, as long as something stays there.
    expect(goal(10, 600)!.goal, beside('Setup', 'left'));
    expect(goal(10, 600, ['Code', 'Setup']), null);
    // It is in this row already.
    expect(goal(300, 440), null);
    // Never onto the cards, only next to them.
    expect(goal(700, 260), (goal: beside('cards', 'bottom'), box: const Rect.fromLTWH(0, 252, 1400, 168)));
    expect(goal(30, 200)!.goal, beside('cards', 'left'));
    // Also outside of the window.
    expect(goal(1500, 200)!.goal, beside('cards', 'right'));
  });

  test('each area shows what was open there last', () {
    const OpenTabs open = (picked: [], before: []);
    expect(openIn(tabs, orderOf(open, isFailed: false)), 'Result');
    // If it failed, the reason is what one looks for, unless the user picked something.
    expect(openIn(tabs, orderOf(open, isFailed: true)), 'Output');
    expect(openIn(tabs, orderOf((picked: ['Why'], before: []), isFailed: true)), 'Why');
    // What was picked in another area is no reason against it.
    expect(openIn(['Result', 'Output'], orderOf((picked: ['Code'], before: []), isFailed: true)), 'Output');
    // The next card: the result again, and next to it what was there.
    const left = ['Code', 'Setup'], right = ['Result', 'Output', 'Terminal'];
    List<String?> shown(OpenTabs open) => [for (final area in [left, right]) openIn(area, orderOf(open, isFailed: false))];
    var now = picking(picking(picking(open, 'Code', left), 'Setup', left), 'Terminal', right);
    expect(shown(now), ['Setup', 'Terminal']);
    expect(shown(nextStep(onlyOfStep(now), null)), ['Setup', 'Result']);
    // Whoever is in the terminal stays there when another step shows without a click.
    expect(shown(nextStep(now, null)), ['Setup', 'Terminal']);
    expect(shown(nextStep(now, 'Code')), ['Code', 'Result']);
    now = picking(now, 'Output', right);
    expect(shown(nextStep(now, null)), ['Setup', 'Result']);
    expect(openIn(['Terminal'], orderOf(nextStep(now, null), isFailed: false)), 'Terminal');
    expect(openIn([], orderOf(now, isFailed: false)), null);
  });

  test('an area stays the same one as long as it shows the same', () {
    List<int> idsOf(List<KnownArea> areas) => [for (final area in areas) area.id];
    final start = named([], [(tabs: ['Result', 'Code', 'Setup'], open: 'Setup')]), first = start.single.id;
    // Another tab of it is open, or one that was not open left.
    expect(idsOf(named(start, [(tabs: ['Result', 'Code', 'Setup'], open: 'Code')])), [first]);
    final apart = named(start, [(tabs: ['Result'], open: 'Result'), (tabs: ['Code', 'Setup'], open: 'Setup')]);
    expect(apart[1].id, first);
    expect(apart[0].id, isNot(first));
    // What is open takes everything along that was typed there.
    final moved = named(start, [(tabs: ['Setup'], open: 'Setup'), (tabs: ['Result', 'Code'], open: 'Result')]);
    expect(moved[0].id, first);
    expect(moved[1].id, isNot(first));
    // Together again.
    final [left, right] = idsOf(moved);
    expect(idsOf(named(moved, [(tabs: ['Result', 'Code', 'Setup'], open: 'Setup')])), [left]);
    expect(idsOf(named(moved, [(tabs: ['Result', 'Code', 'Setup'], open: 'Result')])), [right]);
    final three = named(moved, [(tabs: ['Setup'], open: 'Setup'), (tabs: ['Code'], open: 'Code'), (tabs: ['Result'], open: 'Result')]);
    expect(idsOf(three).toSet().length, 3);
  });

  test('a hidden room has only the row, and a question stands in the largest area', () {
    final hidden = laid(folding(together(), (_) => true), room);
    expect([for (final leaf in hidden.leaves) (leaf.box, leaf.fold)], const [(Rect.fromLTWH(0, 0, 1400, 662), null), (Rect.fromLTWH(0, 674, 1400, 38), 'row')]);
    expect(hidden.leaves[1].tabs, tabs);
    expect((hidden.leaves[0].tabs, largestOf(hidden)), (null, null));
    final part = moved(together(), ['Code'], beside('Result', 'left')), first = laid(part, room);
    expect(largestOf(first)!.tabs, ['Code']);
    expect(largestOf(laid(resized(part, first.edges[1], 300, room), room))!.tabs, isNot(['Code']));
  });

  test('everything can be put back unless only the sizes are other ones', () {
    final wider = resized(usual(), laid(usual(), room).edges[0], 400, room);
    expect((isUsual(wider), laid(wider, room).leaves[0].box.width), (true, 400.0));
    expect(isUsual(moved(usual(), ['Code'], beside('Result', 'left'))), isFalse);
    expect(isUsual(together()), isFalse);
    // A line goes back to where it is in this one, not only to a share.
    final back = laid(evened(wider, laid(wider, room).edges[0], room), room), first = laid(usual(), room);
    expect(back.leaves[0].box.width, closeTo(first.leaves[0].box.width, 1));
    expect([goalWords(into('Why')), goalWords(beside('Why', 'top'))], ['Together with Why', 'Above']);
  });

  test('what is folded is only a strip, and opens as large as it was', () {
    Part fold(Part part, String tab, {bool isFolded = true}) => folding(part, (leaf) => leaf.tabs.contains(tab) ? isFolded : leaf.isFolded);
    List<(String?, String, double)> across(Part part) => [for (final leaf in laid(part, room).leaves) (leaf.fold, leaf.side, leaf.box.width)];
    final open = usual(), wide = [for (final leaf in laid(open, room).leaves) leaf.box.width];
    expect(across(open), [(null, 'left', wide[0]), (null, 'top', wide[1]), ('row', 'bottom', wide[1]), (null, 'right', wide[3])]);
    final folded = fold(open, 'History');
    expect(across(folded).first, ('rail', 'left', 38.0));
    // The other two share what is free as before, and only the line between them can be moved.
    expect(laid(folded, room).edges.map((edge) => (edge.path.length, edge.after)), [(0, 1)]);
    final other = resized(folded, laid(folded, room).edges.single, 700, room);
    expect(across(other)[1].$3, 700);
    final again = laid(fold(other, 'History', isFolded: false), room).leaves;
    expect(again[0].box.width, closeTo(wide[0], 12), reason: 'it is as wide as it was');
    expect([for (final leaf in again) leaf.box.right].last, room.right);
    // All of them, also those that share one place beside the cards.
    final both = folding(moved(together(), ['Code'], beside('Result', 'left')), (_) => true), strips = laid(both, room).leaves;
    expect([for (final leaf in strips) leaf.fold], [null, 'row', 'row']);
    expect([for (final leaf in strips.skip(1)) leaf.box.height], [38, 38]);
    expect((both.isAllFolded, tabsFolded(both).length, leastOf(both).height), (true, tabs.length, 172 + gap + 38));
    // What moves into it opens it, and what moves away does not.
    expect(tabsFolded(moved(folded, ['Code'], into('Views'))), ['Scratchpad', 'Terminal']);
    expect(tabsFolded(moved(folded, ['Views'], into('Code'))), ['History', 'Proposals', 'Scratchpad', 'Terminal']);
    expect(Part(folded.json).isFolded, isFalse);
  });

  test('the tabs on a side are those beside the cards, however they stand there', () {
    expect([for (final side in sides) tabsAt(usual(), side).length], [3, 6, 0, 2]);
    final part = moved(together(), ['Code'], beside('Result', 'left'));
    expect([for (final side in sides) tabsAt(part, side).length], [0, 0, 0, 11]);
  });

  test('with little room, the left side folds first, and what was opened last stays', () {
    List<String> folded(double wide, [String? last]) => tabsFolded(fitting(usual(), Rect.fromLTWH(0, 0, wide, 700), last));
    const below = ['Scratchpad', 'Terminal'], left = ['Views', 'History', 'Proposals'];
    expect(folded(1400), below);
    expect(folded(900), [...left, ...below]);
    expect(folded(700), [...left, ...below, ...ofStep]);
    expect(folded(700, 'Result'), [...left, ...below]);
    expect(folded(700, 'Views'), [...below, ...ofStep]);
  });

  test('whoever never moved anything gets the new places, and nobody else', () {
    Part of(Part areas, {bool isHidden = false}) => Arranging(madeUp((_) => null).$2, Arrangement.of(areas, isHidden: isHidden)).areas;
    // Word for word what the core says, with the fields in its order.
    final fromCore = Arrangement(jsonDecode('{"areas":{"is":"split","parts":[{"is":"cards"},'
        '{"is":"tabs","tabs":["Result","Code","Setup","Output","Why","Story","Scratchpad","Views","History","Proposals","Terminal"]}],'
        '"sizes":[3.0,2.0],"way":"column"},"is_hidden":false}'));
    expect(drawn(Arranging(madeUp((_) => null).$2, fromCore).areas), drawn(usual()));
    expect(drawn(of(together())), drawn(usual()));
    expect(drawn(of(together(), isHidden: true)), drawn(together()));
    final own = resized(together(), laid(together(), room).edges.single, 300, room);
    expect(drawn(of(own)), drawn(together()));
  });

  test('one that opens comes alone, and the key brings all of them back', () {
    final arranging = Arranging(madeUp((_) => null).$2, Arrangement.of(usual(), isHidden: false));
    addTearDown(arranging.dispose);
    List<String> open() => [for (final leaf in arranging.shown.leaves) if (!leaf.isCards && !leaf.isFolded) leaf.tabs.first];
    expect(open(), ['Views', 'Result']);
    arranging.turnAll();
    expect(open(), isEmpty);
    arranging.turnAll();
    expect(open(), ['Views', 'Result']);
    arranging
      ..turnAll()
      ..show('Terminal');
    expect(open(), ['Scratchpad']);
    expect(arranging.isHidden, isFalse);
    arranging.turnSide('right', arranging.shown);
    expect(open(), ['Scratchpad', 'Result']);
    arranging.turnSide('right', arranging.shown);
    arranging.fold('Terminal', isFolded: true);
    expect(open(), isEmpty);
    // Each of them was folded by itself, so there is nothing to bring back but all.
    arranging.turnAll();
    expect(open(), ['Views', 'Scratchpad', 'Result']);
    expect(arranging.turnSide('top', arranging.shown), isFalse);
  });

  testWidgets('the areas are kept once nobody moves them any more', (tester) async {
    final (_, door) = madeUp((_) => null);
    final arranging = Arranging(door, Arrangement({'is_hidden': false, 'areas': {'is': 'cards'}})), ear = Ear(arranging);
    // What it is at first does not have to be kept.
    await tester.pump(const Duration(seconds: 1));
    expect((door.asked.length, drawn(arranging.areas)), (0, drawn(usual())));
    arranging.isHidden = true;
    await tester.pump(const Duration(milliseconds: 200));
    arranging.areas = moved(together(), ['Code'], beside('Result', 'left'));
    await tester.pump(const Duration(milliseconds: 200));
    expect((door.asked.length, ear.times), (0, 2));
    await tester.pump(const Duration(milliseconds: 200));
    expect(door.paths, ['/api/areas']);
    expect(door.asked.single.body, {'is_hidden': true, 'areas': arranging.areas});
    // The app closes at once after the last move.
    arranging.isHidden = false;
    arranging.dispose();
    expect(door.asked.length, 2);
  });
}
