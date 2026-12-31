// What lies above the board at one of its places: a menu, and the bar of a wire. It goes along
// when the board moves, and never outside of what can be seen.

import 'dart:math';

import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart' hide Canvas;

import '../look/theme.dart';
import '../look/wear.dart';
import '../parts/above.dart' show Over;
import 'scene.dart';
import 'view.dart';

/// Air between a menu and the edge of the board, and between it and the buttons.
const _edge = 8.0, _aboveButtons = 12.0;

/// So far from the middle of a wire its bar is.
const _besideWire = 14.0;

/// As near to where it is wanted as there is room.
double _inside(double wanted, double own, double space) => max(_edge, min(wanted, space - own - _edge));

class _AtPlace extends SingleChildLayoutDelegate {
  _AtPlace(this.scene, {required this.placeOf}) : super(relayout: scene);
  final Scene scene;
  final Offset Function(Size own, Size space) placeOf;

  @override
  BoxConstraints getConstraintsForChild(BoxConstraints constraints) => BoxConstraints.loose(constraints.biggest - const Offset(2 * _edge, 2 * _edge) as Size);
  @override
  Offset getPositionForChild(Size size, Size childSize) => placeOf(childSize, size);
  @override
  bool shouldRelayout(_AtPlace old) => true;
}

/// The bar of a wire that was clicked, below its middle, or above it if there is no room. The middle
/// of a long wire can be out of sight, and then the bar is at the edge that is closest.
class AtWire extends StatelessWidget {
  const AtWire({super.key, required this.scene, required this.child});
  final Scene scene;
  final Widget child;

  @override
  Widget build(BuildContext context) => CustomSingleChildLayout(
    delegate: _AtPlace(scene, placeOf: (own, space) {
      final at = scene.middleOfPicked ?? Offset.zero, below = at.dy + _besideWire;
      // Not over the buttons of the board, or a click meant for them would remove the wire.
      final lowest = space.height - buttonsHeight, isBelow = below + own.height + _edge <= lowest;
      return Offset(_inside(at.dx - own.width / 2, own.width, space.width), _inside(isBelow ? below : at.dy - _besideWire - own.height, own.height, lowest));
    }),
    child: child,
  );
}

class OnBoard extends StatelessWidget {
  const OnBoard({super.key, required this.scene, required this.at, required this.isWide, required this.focus, required this.onClose, required this.child});
  final Scene scene;

  /// On the board. Without it, the menu is at the buttons.
  final Offset? at;

  /// It has more on it than a few fields, and what is long in it scrolls by itself.
  final bool isWide;
  final FocusNode focus;
  final VoidCallback onClose;
  final Widget child;

  KeyEventResult _onKey(FocusNode _, KeyEvent event) {
    if (event.logicalKey != LogicalKeyboardKey.escape) return KeyEventResult.ignored;
    if (event is KeyDownEvent) onClose();
    return KeyEventResult.handled;
  }

  @override
  Widget build(BuildContext context) {
    final look = Look.of(context), colours = look.colours;
    return CustomSingleChildLayout(
      delegate: _AtPlace(scene, placeOf: (own, space) {
        final wanted = at == null ? Offset(_aboveButtons, space.height - buttonsHeight - _aboveButtons - own.height) : toWindow(scene.view, at!);
        return Offset(_inside(wanted.dx, own.width, space.width), _inside(wanted.dy, own.height, space.height));
      }),
      child: Focus(
        focusNode: focus, canRequestFocus: false, skipTraversal: true, onKeyEvent: _onKey,
        child: Over(child: Container(
          width: isWide ? 420 : 280,
          decoration: BoxDecoration(
            color: colours.card, border: Border.all(color: colours.tagEdge, width: Shapes.line), borderRadius: BorderRadius.circular(Shapes.roundPanel),
            boxShadow: [BoxShadow(color: colours.shadow, offset: const Offset(0, 6), blurRadius: 18)],
          ),
          child: DefaultTextStyle(
            style: look.words(size: Fonts.calm),
            child: isWide
                ? Padding(padding: const EdgeInsets.all(Gaps.m), child: child)
                : SingleChildScrollView(padding: const EdgeInsets.all(Gaps.m), child: child),
          ),
        )),
      ),
    );
  }
}
