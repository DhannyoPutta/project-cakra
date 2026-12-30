// What turning the wheel means. A touchpad says by itself that it is one, except in a browser.
//
// - The wheel of a mouse turns in notches: zoom.
// - With Ctrl: zoom smoothly.
// - Everything else is two fingers on a touchpad: move the board.

import 'dart:math';
import 'dart:ui';

import 'view.dart';

/// A notch of a mouse is 100 on Windows and 53 on Linux. A wheel that turns smoothly gives less at a time.
const _notch = 100.0, _fewest = 50.0;

/// How much larger one notch makes the board.
const _perNotch = 1.2;

View turned(View view, Offset by, Offset at, {required bool isMouse, bool isCtrl = false, bool isShift = false}) {
  // Some systems make the wheel go sideways themselves while Shift is held.
  final isWheel = isMouse && (by.dx == 0 || by.dy == 0);
  if (isWheel && isShift) return moved(view, Offset(-by.dx - by.dy, 0));
  if (isWheel && by.dx == 0) {
    final far = by.dy.abs();
    // Some mice report several notches at once.
    final notches = far < _fewest ? far / _fewest : min(3, max(1, (far / _notch).round()));
    return zoomed(view, pow(_perNotch, -by.dy.sign * notches).toDouble(), at);
  }
  return isCtrl ? zoomed(view, exp(-by.dy / 100), at) : moved(view, -by);
}
