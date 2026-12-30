// What a screen reader hears on Windows, where Flutter passes on less than elsewhere:
// spikes/12-flutter-risks/windows/RESULT.md says how that was found out.

import 'dart:ui' show Tristate;

import 'package:cakrawala_app/parts/button.dart';
import 'package:cakrawala_app/parts/choice.dart';
import 'package:cakrawala_app/parts/popup.dart';
import 'package:cakrawala_app/parts/question.dart';
import 'package:cakrawala_app/parts/tabs.dart';
import 'package:flutter/semantics.dart';
import 'package:flutter/widgets.dart';
import 'package:flutter_test/flutter_test.dart';

import '../canvas/bed.dart';
import '../canvas/made_up.dart';
import '../see.dart';

const _onWindows = TargetPlatformVariant({TargetPlatform.windows}), _onOthers = TargetPlatformVariant({TargetPlatform.linux, TargetPlatform.macOS});

void main() {
  void nothing() {}
  SemanticsData said(String label) => find.semantics.byLabel(label).evaluate().single.getSemanticsData();
  final buttons = Row(children: [
    Button('Snap', isOn: true, onPress: nothing), Button('Run', onPress: nothing), Switch('Light SQL', isOn: false, onTurn: (_) {}),
  ]);
  final tabs = Tabs(at: 0, count: 2, onGo: (_) {}, children: [Tab('Result', isOn: true, onPress: nothing), Tab('Code', isOn: false, onPress: nothing)]);

  testWidgets('one that stays pressed is something to tick, because a button cannot say that it is on', (tester) async {
    final hears = tester.ensureSemantics();
    await show(tester, buttons);
    expect((said('Snap').flagsCollection.isButton, said('Snap').flagsCollection.isToggled), (false, Tristate.isTrue));
    expect((said('Run').flagsCollection.isButton, said('Run').flagsCollection.isToggled), (true, Tristate.none));
    expect(said('Light SQL').flagsCollection.isToggled, Tristate.isFalse);
    hears.dispose();
  }, variant: _onWindows);

  testWidgets('a tab says that it is one', (tester) async {
    final hears = tester.ensureSemantics();
    await show(tester, tabs);
    expect((said('Result, tab').flagsCollection.isButton, said('Result, tab').flagsCollection.isSelected), (true, Tristate.isTrue));
    expect((said('Code, tab').flagsCollection.isButton, said('Code, tab').flagsCollection.isSelected), (true, Tristate.isFalse));
    hears.dispose();
  }, variant: _onWindows);

  testWidgets('elsewhere they are what they were', (tester) async {
    final hears = tester.ensureSemantics();
    await show(tester, Column(children: [buttons, tabs]));
    expect((said('Snap').flagsCollection.isButton, said('Snap').flagsCollection.isToggled), (true, Tristate.isTrue));
    expect((said('Result').flagsCollection.isButton, said('Result').flagsCollection.isSelected), (false, Tristate.isTrue));
    hears.dispose();
  }, variant: _onOthers);

  testWidgets('the card that is chosen says so, and the board says its keys', (tester) async {
    final hears = tester.ensureSemantics(), flow = madeUp(6), name = flow.cards[1].name;
    await tester.open(Bed(flow: flow, chosen: name));
    final chosen = find.semantics.byPredicate((node) => node.label.contains(', chosen'));
    expect(chosen.evaluate().single.label, contains(name));
    expect(said('Board').tooltip, contains('Tab goes to the next card'));
    hears.dispose();
  }, variant: _onWindows);

  testWidgets('a question says its name when it opens', (tester) async {
    final hears = tester.ensureSemantics();
    await show(tester, Question(about: 'A question before it runs', onLeave: nothing, acts: [Button('Allow', onPress: nothing)], children: const [Text('It wants to start python.')]));
    await tester.pump();
    final has = find.semantics.byPredicate((node) => node.getSemanticsData().flagsCollection.isFocused == Tristate.isTrue).evaluate();
    expect([for (final node in has) node.label], ['A question before it runs']);
    hears.dispose();
  });

  testWidgets('so does a small window', (tester) async {
    final hears = tester.ensureSemantics(), opener = FocusNode();
    addTearDown(opener.dispose);
    await show(tester, Popup(title: 'How heavy this project is', opener: opener, onClose: nothing, children: const [Text('daily, 58 MB')]));
    await tester.pump();
    final has = find.semantics.byPredicate((node) => node.getSemanticsData().flagsCollection.isFocused == Tristate.isTrue).evaluate();
    expect([for (final node in has) node.label], ['How heavy this project is']);
    hears.dispose();
  });
}
