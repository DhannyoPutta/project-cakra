// How the app looks, for all projects: the theme, and what is behind the cards. Each choice shows
// at once.

import 'package:flutter/widgets.dart';

import '../look/theme.dart';
import '../look/wear.dart';
import '../parts/button.dart';
import '../parts/choice.dart';
import '../parts/menu.dart';
import '../parts/popup.dart';
import '../parts/swatches.dart';
import 'row.dart';

const _themes = [('dark', 'Dark'), ('light', 'Light'), ('computer', 'Same as this computer')];

class LookMenu extends StatefulWidget {
  const LookMenu(this.wearing, {super.key});
  final Wearing wearing;

  @override
  State<LookMenu> createState() => _LookMenuState();
}

class _LookMenuState extends State<LookMenu> {
  final _opener = FocusNode();
  bool _isOpen = false;

  @override
  void dispose() {
    _opener.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final Look(:looks, :side) = Look.of(context);
    final wearing = widget.wearing;
    return Popup(
      title: 'Theme', opener: _opener, isOpen: _isOpen, onClose: () => setState(() => _isOpen = false),
      children: [
        Lines(words: 'Theme', all: _themes, value: looks.theme, onPick: (theme) => wearing.looks = wearing.looks.copy(theme: theme)),
        const PopupRule(),
        const PopupTitle('Background of the canvas'),
        Swatches(
          words: 'Background of the canvas', all: [for (final MapEntry(:key, :value) in themes[side]!.canvases.entries) (key, value.back)], value: looks.canvas[side]!,
          onPick: (canvas) => wearing.canvas(side, canvas),
        ),
      ],
      child: SignButton(words: 'How the board looks', sign: Signs.looks, focus: _opener, ring: 0, isOpen: _isOpen, onPress: () => setState(() => _isOpen = !_isOpen)),
    );
  }
}
