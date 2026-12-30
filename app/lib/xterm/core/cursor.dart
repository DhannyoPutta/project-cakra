import 'package:cakrawala_app/xterm/core/cell.dart';

/// How the next letters look.
class CursorStyle {
  int foreground = 0;
  int background = 0;
  int attrs = 0;

  void set(int attr, bool isOn) => attrs = isOn ? attrs | attr : attrs & ~attr;

  void setTo(CursorStyle other) {
    foreground = other.foreground;
    background = other.background;
    attrs = other.attrs;
  }

  void reset() => setTo(CursorStyle());

  static int palette(int index) => (index & 0xFF) | CellColor.palette;
  static int rgb(int r, int g, int b) => ((r & 0xFF) << 16) | ((g & 0xFF) << 8) | (b & 0xFF) | CellColor.rgb;
}
