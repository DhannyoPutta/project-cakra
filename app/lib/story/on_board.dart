// The layer with the beginnings of the stories on the board: what stands there, and whether it
// shows.

import 'package:flutter/foundation.dart';

import '../state.dart';
import '../views/views.dart';
import 'draw.dart';
import 'read.dart';

/// The value of a result, if it is one and is there.
String? wordsOfValue(String name, List<Step> steps) {
  final source = sourceOf(name, steps), found = source == null ? null : valueOf(source);
  return found?.is_ == 'value' ? found!.words : null;
}

/// The first words of each story, by the name of its step.
Map<String, String> beginningsOf(Project state) {
  final steps = state.steps ?? const <Step>[], stories = state.stories, all = <String, String>{};
  for (final step in steps) {
    final text = stories[step.name]?.text ?? '';
    final words = beginning(text, read(text), (name) => wordsOfValue(name, steps));
    if (words.isNotEmpty) all[step.name] = words;
  }
  return all;
}

/// Whether the stories show on the board, in every project. The app has one, for as long as it runs.
class Telling extends ValueNotifier<bool> {
  Telling() : super(false);
}
