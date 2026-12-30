// What the speed test counts with (`tool/speed`). Whether it measures right, it proves itself each time it runs.

import 'dart:io';

import 'package:cakrawala_app/canvas/tidy.dart';
import 'package:cakrawala_app/charts/charts.dart';
import 'package:cakrawala_app/state.dart';
import 'package:cakrawala_app/views/views.dart' show View;
import 'package:flutter_test/flutter_test.dart'; 

import '../tool/speed/frames.dart';
import '../tool/speed/made_up.dart';
import 'cafe.dart';

void main() {
  test('the middle, 95 of 100 and the worst are times that happened', () {
    expect(said([]), {'count': 0});
    expect(said([4]), {'count': 1, 'median': 4, 'of95': 4, 'worst': 4, 'worst_is': 1});
    // From 100 down to 1, so the first one is the worst.
    final all = said([for (var i = 100; i > 0; i--) i.toDouble()]);
    expect(all, {'count': 100, 'median': 51, 'of95': 96, 'worst': 100, 'worst_is': 1});
  });

  test('the café fifty times is a project of 300 cards, each with its own wires', () {
    final one = cafeState(), state = Project(many(one.json, 50)), steps = {for (final step in state.steps!) step.name};
    expect((steps.length, state.wires!.length), (250, 50 * one.wires!.length));
    expect({for (final wire in state.wires!) ...[wire.from, wire.to]}.difference(steps), isEmpty);
    final charts = [for (final chart in state.charts) View(chart)];
    final (:cards, :wires) = cafe(state);
    final all = [...cards, ...cardsOfCharts(charts, const [], const {})], lines = [...wires, ...wiresOfCharts(charts, state.steps!)];
    expect((tidy(all, lines).length, lines.length - wires.length), (300, 50));
  });

  test('the files have as many lines as they say', () {
    for (final text in [sqlOf(5000), pythonOf(5000)]) {
      expect('\n'.allMatches(text).length, 4999);
    }
    expect('\r\n'.allMatches(outputOf(10000)).length, 10000);
  });

  test('nothing of it is in the app', () {
    final all = Directory('lib').listSync(recursive: true).whereType<File>().where((file) => file.path.endsWith('.dart'));
    expect([for (final file in all) if (RegExp(r'''['"/]tool/|made_up''').hasMatch(file.readAsStringSync())) file.path], isEmpty);
  });
}
