// Behind the right button on a picture or chart: the same as its two signs. For the keyboard there are the signs, or
// the menu of the three dots.

import 'dart:typed_data';

import 'package:flutter/gestures.dart';
import 'package:flutter/widgets.dart';

import '../look/theme.dart';
import '../parts/edit_menu.dart';
import '../parts/marking.dart';
import '../parts/menu.dart';
import '../pictures/xml.dart' show isSvg;
import 'give_buttons.dart';
import 'giving.dart';
import 'of_step.dart' show copyPicture;

class GiveMenu extends StatefulWidget {
  const GiveMenu({super.key, required this.give, required this.child});

  /// Without it, there is no menu.
  final Give? give;
  final Widget child;

  @override
  State<GiveMenu> createState() => _GiveMenuState();
}

class _GiveMenuState extends State<GiveMenu> {
  final _focus = FocusNode(skipTraversal: true), _menu = GlobalKey<EditMenuState>();
  FocusNode? _before;

  /// A picture on a card is nearer than the card, and hears it first.
  static int? _heard;

  @override
  void dispose() {
    _focus.dispose();
    super.dispose();
  }

  List<Act> _acts() {
    final give = widget.give, giving = Giving.of(context);
    if (give == null || giving == null) return const [];
    final Give(:what, :kind, :onCopy, :onSave) = give;
    final name = kind.replaceFirst('the ', ''), isSaving = giving.isSaving(what);
    void act(void Function() does) {
      // Whoever wrote something goes on there.
      if (_before?.context?.mounted ?? false) _before!.requestFocus();
      does();
    }

    return [
      if (onCopy != null) Act('Copy $name', sign: Signs.copy, onPick: () => act(() => onCopy(giving))),
      Act(isSaving ? 'Stop saving $name' : 'Download $name', sign: isSaving ? Signs.close : Signs.download, onPick: () => act(() => isSaving ? giving.stop(what) : onSave(giving))),
    ];
  }

  void _onDown(PointerDownEvent event) {
    if (event.buttons != kSecondaryButton || event.pointer == _heard || widget.give == null || Giving.of(context) == null) return;
    _heard = event.pointer;
    final now = FocusManager.instance.primaryFocus;
    if (now != _focus) _before = now;
    _focus.requestFocus();
    // The keyboard comes after the frame, and without it the menu would close again.
    WidgetsBinding.instance
      ..addPostFrameCallback((_) => mounted ? _menu.currentState?.open(event.position) : null)
      ..ensureVisualUpdate();
  }

  @override
  Widget build(BuildContext context) => OwnHands(hasWords: true, child: Listener(
    behavior: HitTestBehavior.translucent, onPointerDown: _onDown,
    child: Focus(
      focusNode: _focus, includeSemantics: false, onKeyEvent: (_, event) => (_menu.currentState?.onKey(event) ?? false) ? KeyEventResult.handled : KeyEventResult.ignored,
      child: EditMenu(key: _menu, opener: _focus, acts: _acts, child: widget.child),
    ),
  ));
}

/// Of a picture that is no result by itself, such as one in a story. `name` is what a file with it is called, without its ending.
Give givePicture(Uint8List bytes, {required Object what, required String name, required String about}) => Give(
  what: what, kind: 'the picture', about: about, onCopy: (giving) => giving.copy(() => copyPicture(bytes)),
  onSave: (giving) => giving.save(what, '$name.${endingOf(bytes)}', (_, _) async => Stream.value(bytes)),
);

/// By what is in it, and not by what somebody says that it is.
String endingOf(Uint8List bytes) {
  bool has(List<int> own, [int from = 0]) => bytes.length >= from + own.length && Iterable<int>.generate(own.length).every((i) => bytes[from + i] == own[i]);
  if (has([0xff, 0xd8, 0xff])) return 'jpg';
  if (has([0x47, 0x49, 0x46, 0x38])) return 'gif';
  if (has([0x57, 0x45, 0x42, 0x50], 8)) return 'webp';
  return isSvg(bytes) ? 'svg' : 'png';
}
