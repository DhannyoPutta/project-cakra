import 'package:cakrawala_app/system/aloud.dart';
import 'package:flutter/widgets.dart';
import 'package:flutter_test/flutter_test.dart';

import '../see.dart';

void main() {
  Future<List<String>> after(WidgetTester tester, List<String> all) async {
    await show(tester, Column(children: [
      for (final words in all) Semantics(container: true, liveRegion: true, label: words, child: const SizedBox(width: 9, height: 9)),
      Semantics(container: true, label: 'quiet ${all.length}', child: const SizedBox(width: 9, height: 9)),
    ]));
    await tester.pump();
    return [for (final one in tester.takeAnnouncements()) one.message];
  }

  testWidgets('windows calls out what is new or changes, and only that', (tester) async {
    final hears = tester.ensureSemantics(), aloud = Aloud()..begin();
    addTearDown(aloud.end);
    expect(await after(tester, ['3 steps done']), isEmpty, reason: 'it was there from the start');
    expect(await after(tester, ['3 steps done']), isEmpty);
    expect(await after(tester, ['Running 3 steps']), ['Running 3 steps']);
    expect(await after(tester, ['Running 3 steps', 'Cakrawala has ended.']), ['Cakrawala has ended.']);
    expect(await after(tester, ['', 'Cakrawala has ended.']), isEmpty);
    expect(await after(tester, ['3 steps done', 'Cakrawala has ended.']), ['3 steps done']);
    hears.dispose();
  }, variant: TargetPlatformVariant.only(TargetPlatform.windows));

  testWidgets('elsewhere the system does that by itself', (tester) async {
    final hears = tester.ensureSemantics(), aloud = Aloud()..begin();
    addTearDown(aloud.end);
    await after(tester, ['a']);
    expect(await after(tester, ['b']), isEmpty);
    hears.dispose();
  }, variant: TargetPlatformVariant.only(TargetPlatform.linux));

  testWidgets('nobody is asked to look while no screen reader listens', (tester) async {
    final aloud = Aloud()..begin();
    addTearDown(aloud.end);
    await after(tester, ['a']);
    expect(await after(tester, ['b']), isEmpty);
  }, semanticsEnabled: false, variant: TargetPlatformVariant.only(TargetPlatform.windows));
}
