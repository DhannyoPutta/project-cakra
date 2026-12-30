// What a step printed, and why it would run or not.

import 'package:flutter/widgets.dart';

import '../core/door.dart';
import '../core/here.dart';
import '../look/theme.dart';
import '../look/wear.dart';
import '../parts/scrolled.dart';
import '../state.dart';
import 'seen.dart';

Widget _box(Widget child) => SliverToBoxAdapter(child: child);

/// All that a run of the step wrote.
class Output extends StatelessWidget {
  const Output({super.key, required this.step});
  final Seen step;

  @override
  Widget build(BuildContext context) => Load<Json>(
    what: step.version, load: (server, signal) => server.read(step.name, 'log', signal: signal),
    builder: (context, value, problem) {
      final Standing(:is_, :message) = step.standing;
      final look = Look.of(context);
      final String? when = value?['when'], text = value?['text'], instead = value?['instead'];
      return Scrolled(isText: true, about: 'Output of ${step.name}', slivers: [
        if (problem != null) _box(Note(sentence(problem)))
        else if (value != null) ...[
          if (when != null) _box(Padding(
            padding: const EdgeInsets.only(bottom: Gaps.s), child: Text(when, style: look.words(size: Fonts.small, colour: look.colours.soft)),
          )),
          if (is_ == 'failed' && message != null) _box(Printed(message, colour: look.colours.extreme)),
          if (value['has_more'] == true) _box(const Note('Only the end of it:')),
          if (text == null && !isSaid(instead ?? '', message)) _box(Note(sentence(instead ?? ''))),
          if (text != null && !isSaid(text, message)) PrintedLong(text),
        ],
      ]);
    },
  );
}

class Why extends StatelessWidget {
  const Why({super.key, required this.step});
  final Seen step;

  @override
  Widget build(BuildContext context) => Load<Json>(
    what: step.version, load: (server, signal) => server.read(step.name, 'why', signal: signal),
    builder: (context, value, problem) {
      final Seen(:unknown, :slow, :trouble, :mistake) = step;
      final look = Look.of(context), colours = look.colours;
      final places = [...?slow?.places, ?unknown?.place];
      Widget said(String first, Color? colour, [String rest = '']) => Padding(
        padding: const EdgeInsets.only(bottom: Gaps.s),
        child: Text.rich(TextSpan(children: [TextSpan(text: first, style: TextStyle(color: colour)), TextSpan(text: rest)]), style: look.words()),
      );
      return Scrolled.one(isText: true, about: 'Why of ${step.name}', Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
        if (value != null) said(sentence(value['text']), null),
        if (problem != null) Note(sentence(problem)),
        if (trouble != null) said(sentence(trouble), colours.extreme),
        // That one is in Result.
        if (unknown != null && mistake == null) said('Its weight is unknown.', colours.note, ' ${unknown.why}'),
        if (slow != null) said('What makes it heavy:', look.tone(gradeOf(step)?.tone), ' ${slow.why}'),
        for (final Place(:at, :code) in places)
          Padding(padding: const EdgeInsets.only(bottom: Gaps.s), child: SizedBox(width: double.infinity, child: Text.rich(
            TextSpan(children: [TextSpan(text: at, style: TextStyle(color: colours.soft)), TextSpan(text: ' $code')]),
            style: look.words(size: Fonts.point, line: 1.55 * Fonts.point, isCode: true),
          ))),
      ]));
    },
  );
}
