// What a step got, gave and could use in an earlier run. Only to look at.

import 'package:flutter/widgets.dart';

import '../look/theme.dart';
import '../look/wear.dart';
import '../named.dart';
import '../parts/scrolled.dart';
import '../parts/section.dart';
import '../state.dart';
import 'seen.dart';
import 'setup.dart';

class SetupThen extends StatelessWidget {
  const SetupThen({super.key, required this.step, required this.state});
  final Seen step;
  final Project state;

  @override
  Widget build(BuildContext context) {
    final Setup(:settings, :may) = step.setup;
    final look = Look.of(context), code = look.words(size: Fonts.point, line: Fonts.line, isCode: true);
    // Names look like names, and the words between them do not.
    Widget one(List<(String, {bool isName})> words) => Text.rich(TextSpan(children: [
      for (final (i, (text, :isName)) in words.indexed) TextSpan(text: i == 0 ? text : ' $text', style: isName ? code : null),
    ]));
    final gets = [
      for (final Input(:name, :from, :result) in step.inputs) one([(name, isName: true), ('from', isName: false),
          (result == 'output' ? from : '$from.$result', isName: true)]),
      for (final (:from, :answer) in waitsOf(state, step.name))
        one([(answer == null ? 'after' : 'when', isName: false), (from, isName: true), if (answer != null) ('says $answer', isName: false)]),
    ];
    final uses = may == null ? null : mayWords(may);
    return Scrolled.one(isText: true, about: 'Setup of ${step.name}', Column(crossAxisAlignment: CrossAxisAlignment.stretch, spacing: Gaps.s, children: [
      if (step.kind == 'data')
        NamedRow(words: 'File', children: [Text(step.file ?? '', style: code)])
      else ...[
        NamedRow(words: 'Gets', children: gets.isEmpty ? [Text('nothing', style: TextStyle(color: look.colours.soft))] : gets),
        NamedRow(words: 'Gives', children: [for (final Result(:name, :type) in step.results) one([(name, isName: true), (type, isName: false)])]),
        if (settings != null && settings.isNotEmpty)
          NamedRow(words: 'Settings', children: [for (final Setting(:name, :value) in settings) one([(name, isName: true), (value, isName: false)])]),
        if (uses != null) NamedRow(words: 'May use', children: [Named(uses)]),
      ],
    ]));
  }
}
