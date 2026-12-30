/// What programs want to know about the mouse.
enum MouseMode { none, clicks, buttons, drags, moves }

/// How they are told: [normal] has room for 223 columns only.
enum MouseReportMode { normal, sgr }

enum TerminalMouseButton {
  left(0),
  middle(1),
  right(2),
  none(3),
  wheelUp(64),
  wheelDown(65);

  const TerminalMouseButton(this.id);
  final int id;
  bool get isWheel => id >= 64;
}

enum TerminalMouseAction { down, up, move }

/// What a program is told when the mouse does something at this cell, or null when it does not want to know.
String? reportOf(TerminalMouseButton button, TerminalMouseAction action, int x, int y, MouseMode mode, MouseReportMode form, {bool shift = false, bool alt = false, bool ctrl = false}) {
  final isMove = action == TerminalMouseAction.move, isUp = action == TerminalMouseAction.up;
  final isWanted = switch (mode) {
    MouseMode.none => false,
    MouseMode.clicks => action == TerminalMouseAction.down && !button.isWheel,
    MouseMode.buttons => !isMove,
    MouseMode.drags => !isMove || button != TerminalMouseButton.none,
    MouseMode.moves => true,
  };
  if (!isWanted || button.isWheel && isUp) return null;
  final keys = mode == MouseMode.clicks ? 0 : (shift ? 4 : 0) + (alt ? 8 : 0) + (ctrl ? 16 : 0);
  // The old ways do not say which button was let go.
  final id = (isUp && form != MouseReportMode.sgr ? 3 : button.id) + (isMove ? 32 : 0) + keys;
  x++;
  y++;
  if (form == MouseReportMode.sgr) return '\x1b[<$id;$x;$y${isUp ? 'm' : 'M'}';
  return x > 223 || y > 223 ? null : '\x1b[M${String.fromCharCodes([32 + id, 32 + x, 32 + y])}';
}
