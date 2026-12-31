// Which part of a plane shows, and where each number of it is on the stage. Knows nothing of widgets.

import 'dart:math';
import 'dart:ui';

import 'package:flutter/foundation.dart';

class Sight extends ChangeNotifier {
  Sight({required this.rows, required this.columns, this.ratio = 1, this.isTrue = false, this.isUpward = false, this.isBackward = false})
    : _middle = Offset(columns / 2, rows / 2);

  final int rows, columns;

  /// How high a cell is, compared to how wide it is.
  final double ratio;

  /// Always in that ratio, such as a scan. Another plane fills the stage if it is very long.
  final bool isTrue;

  /// The first row is at the bottom, and the first column at the right.
  final bool isUpward, isBackward;

  /// So large is a cell when somebody came as close as possible.
  static const near = 72.0;

  /// One can read the number in a cell from there on.
  static const readable = Size(46, 17);

  Size _room = Size.zero;
  Size get room => _room;

  /// What the stage has for it. It is laid out right after that, so nobody has to hear of it.
  set room(Size next) {
    if (next == _room) return;
    _room = next;
    _keepIn();
  }

  /// The cell when all of the plane fits.
  Size get _fit {
    if (_room.isEmpty || rows == 0 || columns == 0) return const Size(1, 1);
    final wide = min(_room.width / columns, _room.height / (rows * ratio)), all = Size(wide * columns, wide * ratio * rows);
    final isThin = all.width < _room.width / 3 || all.height < _room.height / 3;
    if (isTrue || !isThin) return Size(min(wide, near), min(wide, near) * ratio);
    return Size(min(_room.width / columns, 2 * near), min(_room.height / rows, near));
  }

  double _zoom = 1;
  double get zoom => _zoom;

  /// The place in the middle of the stage, in cells as they show.
  Offset _middle;
  Offset get middle => _middle;

  double get mostZoom => max(1, max(near / _fit.width, near / _fit.height));

  Size cellAt(double zoom) {
    final fit = _fit;
    return isTrue ? fit * min(zoom, max(1, near / min(fit.width, fit.height))) : Size(min(fit.width * zoom, max(fit.width, near)), min(fit.height * zoom, max(fit.height, near)));
  }

  /// How large a cell is now.
  Size get cell => cellAt(_zoom);

  /// Where all of the plane is, so that `middle` is in the middle of the room.
  Rect get box {
    final size = Size(cell.width * columns, cell.height * rows);
    return Offset(
      size.width <= _room.width ? (_room.width - size.width) / 2 : _room.width / 2 - _middle.dx * cell.width,
      size.height <= _room.height ? (_room.height - size.height) / 2 : _room.height / 2 - _middle.dy * cell.height,
    ) & size;
  }

  /// Nothing beside the plane has to be seen.
  void _keepIn() {
    double keep(double at, double all, double seen) => seen >= all ? all / 2 : at.clamp(seen / 2, all - seen / 2);
    _middle = Offset(keep(_middle.dx, columns.toDouble(), _room.width / cell.width), keep(_middle.dy, rows.toDouble(), _room.height / cell.height));
  }

  void look({double? zoom, Offset? middle}) {
    final was = (_zoom, _middle);
    _zoom = (zoom ?? _zoom).clamp(1, mostZoom).toDouble();
    _middle = middle ?? _middle;
    _keepIn();
    if (was != (_zoom, _middle)) notifyListeners();
  }

  void showAll() => look(zoom: 1);

  /// What is under this point of the room stays there.
  void zoomAt(double by, Offset at) {
    final now = box, cell = this.cell, next = (_zoom * by).clamp(1, mostZoom).toDouble(), grown = cellAt(next);
    final under = Offset((at.dx - now.left) / cell.width, (at.dy - now.top) / cell.height);
    look(zoom: next, middle: Offset(under.dx + (_room.width / 2 - at.dx) / grown.width, under.dy + (_room.height / 2 - at.dy) / grown.height));
  }

  void move(Offset by) => look(middle: _middle - Offset(by.dx / cell.width, by.dy / cell.height));

  /// From rows and columns of the file to where they show, and back. Both ways are the same.
  int shownRow(int row) => isUpward ? rows - 1 - row : row;
  int shownColumn(int column) => isBackward ? columns - 1 - column : column;

  /// The cell under a point of the room.
  ({int row, int column})? cellUnder(Offset at) {
    final now = box, cell = this.cell;
    if (!now.contains(at) || rows == 0 || columns == 0) return null;
    final down = min(rows - 1, (at.dy - now.top) ~/ cell.height), across = min(columns - 1, (at.dx - now.left) ~/ cell.width);
    return (row: shownRow(down), column: shownColumn(across));
  }

  /// Where these rows and columns of the file are, each from the first to before the last.
  Rect rectOf(int fromRow, int toRow, int fromColumn, int toColumn) {
    final now = box, cell = this.cell;
    final top = isUpward ? rows - toRow : fromRow, bottom = isUpward ? rows - fromRow : toRow;
    final left = isBackward ? columns - toColumn : fromColumn, right = isBackward ? columns - fromColumn : toColumn;
    return Rect.fromLTRB(now.left + left * cell.width, now.top + top * cell.height, now.left + right * cell.width, now.top + bottom * cell.height);
  }

  /// What shows, as rows and columns of the file, and `more` of that on each side.
  ({int fromRow, int toRow, int fromColumn, int toColumn}) seen({double more = 0}) {
    final now = box, cell = this.cell, wide = _room.width * more, high = _room.height * more;
    int at(double place, int all) => place.clamp(0, all).toInt();
    final top = at(((-high - now.top) / cell.height).floorToDouble(), rows), bottom = at(((_room.height + high - now.top) / cell.height).ceilToDouble(), rows);
    final left = at(((-wide - now.left) / cell.width).floorToDouble(), columns), right = at(((_room.width + wide - now.left) / cell.width).ceilToDouble(), columns);
    return (
      fromRow: isUpward ? rows - bottom : top, toRow: isUpward ? rows - top : bottom,
      fromColumn: isBackward ? columns - right : left, toColumn: isBackward ? columns - left : right,
    );
  }

  bool shows(int row, int column) {
    final (:fromRow, :toRow, :fromColumn, :toColumn) = seen();
    return row >= fromRow && row < toRow && column >= fromColumn && column < toColumn;
  }

  /// Brings a cell into sight, in the middle if it was not there. With `isNear`, one can read it.
  void bring(int row, int column, {bool isNear = false}) {
    final to = Offset(shownColumn(column) + 0.5, shownRow(row) + 0.5);
    var zoom = _zoom;
    if (isNear) {
      final wanted = max(readable.width / _fit.width, readable.height / _fit.height) * 1.1;
      zoom = max(zoom, min(mostZoom, wanted));
    }
    if (zoom != _zoom || !shows(row, column)) look(zoom: zoom, middle: to);
  }

  bool get isReadable => cell.width >= readable.width && cell.height >= readable.height;
}
