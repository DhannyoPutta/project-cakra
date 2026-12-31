// The file that somebody picked on the wall: all of its picture, and what is known about it.

import 'dart:typed_data';

import 'package:flutter/widgets.dart' hide Column;

import '../../core/here.dart';
import '../../look/theme.dart';
import '../../look/wear.dart';
import '../../parts/button.dart';
import '../../parts/photo.dart';
import '../../parts/scrolled.dart';
import '../../state.dart' show large, sentence;
import '../around.dart';
import 'told.dart';
import 'wall_lens.dart';

class WallPicked extends StatelessWidget {
  const WallPicked(this.lens, {super.key});
  final WallLens lens;

  @override
  Widget build(BuildContext context) {
    final WallLens(:pickedThing, :things, :plan, :told) = lens;
    final look = Look.of(context);
    if (pickedThing == null) return sideOf(const [Note('Click a file on the wall to see all of it here.')], about: 'Picked');
    final name = things.names[pickedThing], pair = plan.pair, wrong = pair == null ? null : isWrong(pair, pickedThing), isSeen = lens.pickedPlace != null;
    return sideOf(about: 'Picked: $name', [
      if (isPicture(name))
        ConstrainedBox(
          constraints: const BoxConstraints(maxHeight: 340),
          child: Load<Uint8List>(
            what: (lens, pickedThing), load: (server, signal) => server.fetchImage(lens.step, lens.result, name, signal: signal),
            builder: (context, bytes, problem) => problem != null ? Note(sentence(large(problem))) : bytes == null ? const SizedBox(height: 160) : ClipRRect(
              borderRadius: BorderRadius.circular(Shapes.roundWell), child: Photo(bytes, words: name)),
          ),
        ),
      Padding(padding: const EdgeInsets.symmetric(vertical: Gaps.s), child: Text(lastOf(name), style: look.words(size: Fonts.calm, line: Fonts.line, weight: Fonts.strong, isCode: true))),
      if (!isSeen) const Note('It does not stand on the wall now, because of what you chose there.'),
      if (wrong ?? false) Padding(
        padding: const EdgeInsets.only(bottom: Gaps.s),
        child: Text('✕ Wrong: ${pair!.guess.wordOf(pickedThing)}, and it is ${lastOf(pair.truth.wordOf(pickedThing)!)}', style: look.words(size: Fonts.calm, line: Fonts.line, colour: look.colours.heavy)),
      ),
      Facts([
        if (name.contains('/')) Facts.one('folder', name.substring(0, name.lastIndexOf('/'))),
        Facts.one('size', sizeWords(things.bytes[pickedThing])),
      ]),
      if (told != null) ...[
        SideTitle('From ${told.from.step}'),
        if (told.columns.every((one) => one.shownOf(pickedThing) == null)) const Note('It has no row there.')
        else Facts([for (final one in told.columns) Facts.one(one.name, one.shownOf(pickedThing) ?? 'nothing')]),
      ],
      const SizedBox(height: Gaps.m),
      Wrap(spacing: Gaps.s, runSpacing: Gaps.s, children: [
        Button('Open', isLow: true, hint: 'Enter, or two clicks', onPress: lens.openPicked),
        if (pair != null) ...[
          Button('Wrong before', isLow: true, hint: 'Shift and N', onPress: () => lens.toWrong(-1)),
          Button('Next wrong', isLow: true, hint: 'N', onPress: () => lens.toWrong(1)),
        ],
      ]),
    ]);
  }
}
