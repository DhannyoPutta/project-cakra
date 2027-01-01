// Some cells as a picture, in the colours of now. A picture is made beside the frames, so the one
// before stays until the new one is there.

import 'dart:ui' as ui;

import '../../core/teller.dart';
import '../../parts/photo.dart' show paintPhoto;
import 'cells.dart';

class Toned extends Teller {
  Cells? _wanted;
  Shade? _shade;
  int _turn = 0;

  /// The picture, and what it shows. Both change at the same moment.
  ({ui.Image image, Cells cells})? get now => _now;
  ({ui.Image image, Cells cells})? _now;

  set cells(Cells? next) {
    if (identical(next, _wanted)) return;
    _wanted = next;
    if (next == null) {
      _now?.image.dispose();
      _now = null;
    }
    _paint();
  }

  set shade(Shade? next) {
    if (next == _shade) return;
    _shade = next;
    _paint();
  }

  void _paint() {
    final turn = ++_turn, cells = _wanted, shade = _shade;
    if (cells == null || shade == null || cells.wide == 0 || cells.high == 0) return;
    paintPhoto(shade.paint(cells), cells.wide, cells.high, (image) {
      if (isGone || turn != _turn) return image.dispose();
      _now?.image.dispose();
      _now = (image: image, cells: cells);
      tell();
    });
  }

  @override
  void dispose() {
    _now?.image.dispose();
    super.dispose();
  }
}
