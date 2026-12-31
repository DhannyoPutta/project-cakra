// What the top row has because the window has no bar of the system: the logo, free places where somebody can take the
// window, and the buttons for the window itself.

import 'package:flutter/foundation.dart';
import 'package:flutter/widgets.dart';

import '../look/path.dart';
import '../look/theme.dart';
import '../look/wear.dart';
import '../parts/button.dart';
import '../parts/press.dart';
import '../system/larger.dart';
import '../system/own_frame.dart';
import '../system/system.dart';

/// A Mac draws three round buttons of its own at the left, over what we draw.
bool get _isMac => defaultTargetPlatform == TargetPlatform.macOS;

/// In the corner at the top right, where every program has them: how the app looks, and what happens to the window.
class WindowButtons extends StatelessWidget {
  const WindowButtons({super.key, this.settings, this.look});

  /// The buttons for the settings and for how the app looks, once somebody can choose that.
  final Widget? settings, look;

  static const _gap = Gaps.s;

  /// How much of the row under them stays empty, up to the right edge of what is in the window.
  static double get room => 2 * WindowButton.width + (_isMac ? 0 : _gap + 3 * WindowButton.width) - Gaps.l;

  @override
  Widget build(BuildContext context) => Semantics(
    container: true, explicitChildNodes: true, label: 'Window',
    child: Row(mainAxisSize: MainAxisSize.min, children: [
      ?settings,
      ?look,
      if (!_isMac) ...[
        const Grip(child: SizedBox(width: _gap, height: WindowButton.height)),
        WindowButton(words: 'Minimize', sign: Signs.minimize, onPress: () => system.minimize()),
        ValueListenableBuilder(
          valueListenable: system.isFull,
          builder: (context, isFull, _) => Grip(isFull: true, child: WindowButton(
            words: isFull ? 'Restore' : 'Maximize', sign: isFull ? Signs.unmaximize : Signs.maximize, onPress: () => system.toggleFull(),
          )),
        ),
        WindowButton(words: 'Close', sign: Signs.closeWindow, over: _closing, onPress: () => system.close()),
      ],
    ]),
  );

  /// The one of Windows, in each theme.
  static const _closing = (back: Color(0xffc42b1c), sign: Color(0xffffffff));
}

class WindowButton extends StatelessWidget {
  const WindowButton({super.key, required this.words, required this.sign, required this.onPress, this.isOpen, this.focus, this.over});
  final String words, sign;
  final VoidCallback onPress;
  final bool? isOpen;
  final FocusNode? focus;

  /// Its colours under the pointer, if they are others.
  final ({Color back, Color sign})? over;

  static const width = 46.0, height = 34.0;

  @override
  Widget build(BuildContext context) => Press(
    // Its edges are those of the window, so the ring is inside.
    hint: words, about: words, onPress: onPress, isOpen: isOpen, focus: focus, ring: -Shapes.focus - 1, takesKeys: isOpen != null,
    builder: (context, now) {
      final colours = Look.of(context).colours, isActive = now.isOver || (isOpen ?? false);
      return Container(
        width: width, height: height, alignment: Alignment.center, color: isActive ? (over?.back ?? colours.tabHover) : null,
        child: Shape(sign, colour: isActive ? (over?.sign ?? colours.text) : colours.soft),
      );
    },
  );
}

/// The logo, at the left end of the row.
class WindowBegin extends StatelessWidget {
  const WindowBegin({super.key});

  /// So far the round buttons of a Mac reach, in its own points.
  static const _round = 78.0;

  @override
  Widget build(BuildContext context) {
    const dial = Grip(child: SizedBox(width: 32, height: WindowButton.height, child: Align(
      alignment: Alignment.bottomLeft, child: Padding(padding: EdgeInsets.only(bottom: Gaps.s), child: Dial()),
    )));
    if (!_isMac) return dial;
    return ListenableBuilder(
      listenable: Listenable.merge([system.isFull, larger]),
      // They hide while it fills the screen.
      builder: (context, child) => Row(mainAxisSize: MainAxisSize.min, children: [SizedBox(width: system.isFull.value ? 0 : (_round / larger.value - Gaps.l).clamp(0, _round)), child!]),
      child: dial,
    );
  }
}

/// The row while there are no tabs to show in it.
class WindowRow extends StatelessWidget {
  const WindowRow({super.key});

  @override
  Widget build(BuildContext context) => SizedBox(height: WindowButton.height, child: Row(children: [
    const WindowBegin(), const Expanded(child: Grip()), SizedBox(width: WindowButtons.room),
  ]));
}

/// The logo, without its tile.
class Dial extends StatelessWidget {
  const Dial({super.key});

  @override
  Widget build(BuildContext context) => const CustomPaint(size: Size.square(18), painter: _DialPainter());
}

/// The one for small sizes, from `cakrawala-icon-small.svg`. Nobody turns it, gives it other colours or closes its gaps.
class _DialPainter extends CustomPainter {
  const _DialPainter();

  static const _pieces = [
    (Color(0xff5aa5f8), 'M5.99 39.25 A27 27 0 0 1 42.84 7.27 L27.97 34.61 C20.54 35.03 13.79 36.61 5.99 39.25 Z'),
    (Color(0xff2f74cc), 'M46.38 9.15 A27 27 0 0 1 58.01 39.25 C50.20 36.61 43.44 35.02 36.00 34.61 Z'),
    (Color(0xff3a82dc), 'M8.30 44.93 C15.62 42.59 22.13 41.25 29.36 40.99 C32.21 46.31 34.21 52.69 34.96 58.84 A27 27 0 0 1 8.30 44.93 Z'),
    (Color(0xff2560ad), 'M35.83 41.04 C42.59 41.40 48.78 42.72 55.70 44.93 A27 27 0 0 1 41.20 57.38 C40.33 51.71 38.44 45.94 35.83 41.04 Z'),
  ];

  @override
  void paint(Canvas canvas, Size size) {
    canvas.scale(size.width / 64);
    for (final (colour, piece) in _pieces) {
      canvas.drawPath(pathOf(piece), Paint()..color = colour);
    }
  }

  @override
  bool shouldRepaint(_DialPainter old) => false;
}
