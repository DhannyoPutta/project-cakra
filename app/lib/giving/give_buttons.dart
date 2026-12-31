// The two quiet signs at the right of the first line of a result: one copies it, the other saves it.

import 'package:flutter/widgets.dart';

import '../look/theme.dart';
import '../parts/button.dart';
import 'giving.dart';

/// What the buttons do with one thing.
@immutable
class Give {
  const Give({required this.what, required this.kind, required this.about, this.onCopy, required this.onSave});

  /// Tells it from everything else in the project.
  final Object what;

  /// Such as `the picture`.
  final String kind;

  /// Which one it is, for screen readers: `picture of chart`.
  final String about;

  /// Without it, there is nothing that another program could paste.
  final void Function(Giving giving)? onCopy;
  final void Function(Giving giving) onSave;
}

class GiveButtons extends StatelessWidget {
  const GiveButtons(this.give, {super.key});
  final Give give;

  @override
  Widget build(BuildContext context) {
    final giving = Giving.of(context);
    final Give(:what, :kind, :about, :onCopy, :onSave) = give;
    if (giving == null) return const SizedBox();
    final isSaving = giving.isSaving(what);
    return Row(mainAxisSize: MainAxisSize.min, spacing: Gaps.xs, children: [
      if (onCopy != null) SignButton(words: 'Copy $kind', about: 'Copy $kind, $about', sign: Signs.copy, isLow: true, onPress: () => onCopy(giving)),
      // The same button, so that the keyboard stays on it.
      SignButton(
        words: isSaving ? 'Stop saving $kind' : 'Download $kind', about: '${isSaving ? 'Stop saving' : 'Download'} $kind, $about',
        sign: isSaving ? Signs.close : Signs.download, isLow: true, onPress: () => isSaving ? giving.stop(what) : onSave(giving),
      ),
    ]);
  }
}
