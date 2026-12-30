// The café example after a run, exactly as the core gave it. Another copy each time.

import 'dart:convert';
import 'dart:io';

import 'package:cakrawala_app/canvas/cards.dart';
import 'package:cakrawala_app/core/door.dart';
import 'package:cakrawala_app/state.dart';

Project cafeState([Json changed = const {}]) => Project({...jsonDecode(File('test/cafe.json').readAsStringSync()) as Json, ...changed});

/// The step of the state itself: what is changed in its `json` is changed in the state.
Step stepOf(Project state, String name) => state.steps!.firstWhere((step) => step.name == name);

({List<Card> cards, List<Wire> wires}) cafe([Project? given]) {
  final state = given ?? cafeState(), steps = {for (final step in state.steps!) step.name: step};
  return (cards: [for (final step in state.steps!) cardOf(step, steps, state.overall?.heaviest?.step, (_, _) => null)], wires: wiresOf(state));
}
