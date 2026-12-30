// The story of a step as it was in an earlier run, with the values and charts of that run. Nobody can
// change it.

import 'package:flutter/widgets.dart';

import '../history/history.dart';
import '../views/card_parts.dart';
import 'story.dart';

/// It takes all the room there is, and scrolls itself. The results come from `Here.of(context)`, which
/// is the core as of that run.
class StoryThen extends StatelessWidget {
  const StoryThen({super.key, required this.step, required this.state, required this.parts});
  final String step;
  final Then state;
  final CardParts parts;

  @override
  Widget build(BuildContext context) => ToldStory(key: ValueKey((state.past.id, step)), step: step, state: state, parts: parts);
}
