// Where one tab can go, for whoever does not drag it.

import 'package:flutter/widgets.dart';

import '../look/theme.dart';
import '../look/wear.dart';
import '../parts/button.dart';
import '../parts/menu.dart';
import '../parts/popup.dart';
import 'areas.dart';

class MoveMenu extends StatelessWidget {
  const MoveMenu({
    super.key, required this.tab, required this.tabs, required this.others, required this.opener, required this.at, required this.isUsual, required this.onMove,
    required this.onReset, required this.onClose,
  });

  final String tab;

  /// All that stand in its row, and the rows of the other areas.
  final List<String> tabs;
  final List<List<String>> others;
  final FocusNode opener;
  final Offset? at;

  /// Everything is as it was at first.
  final bool isUsual;
  final ValueChanged<Goal> onMove;
  final VoidCallback onReset, onClose;

  @override
  Widget build(BuildContext context) {
    final rest = [for (final other in tabs) if (other != tab) other];
    return Popup(title: 'Move $tab', opener: opener, at: at, onClose: onClose, children: [
      if (rest.isNotEmpty) _NextTo(words: 'Next to ${rest.length == 1 ? rest.single : 'this area'}', onPick: (side) => onMove((at: rest.first, side: side))),
      _NextTo(words: 'Next to the cards', onPick: (side) => onMove((at: 'cards', side: side))),
      for (final tabs in others) Item('Together with ${tabs.join(', ')}', key: ValueKey(tabs.first), onPress: () => onMove((at: tabs.first, side: null))),
      if (!isUsual) Item('Put everything back', isApart: true, onPress: onReset),
    ]);
  }
}

class _NextTo extends StatelessWidget {
  const _NextTo({required this.words, required this.onPick});
  final String words;
  final ValueChanged<String> onPick;

  static const _signs = {'left': Signs.toLeft, 'right': Signs.toRight, 'top': Signs.toTop, 'bottom': Signs.toBottom};

  @override
  Widget build(BuildContext context) => Semantics(
    container: true, explicitChildNodes: true, label: words,
    child: Container(
      constraints: const BoxConstraints(minHeight: Heights.item), padding: const EdgeInsets.only(left: Gaps.s),
      child: Row(spacing: Gaps.xs, children: [
        Expanded(child: Padding(
          padding: const EdgeInsets.only(right: Gaps.m),
          child: ExcludeSemantics(child: Text(words, style: Look.of(context).words(size: Fonts.calm, line: Fonts.line))),
        )),
        for (final side in sides) SignButton(words: sideWords(side), sign: _signs[side]!, isLow: true, onPress: () => onPick(side)),
      ]),
    ),
  );
}
