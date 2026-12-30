// Reads the lines of a chart as SVG writes them in `d`. Unlike `look/path.dart`, it keeps none of
// them, because each chart has its own and a thread of many rows is long.

import 'dart:ui';

const _zero = 0x30, _nine = 0x39, _dot = 0x2e, _minus = 0x2d, _plus = 0x2b, _e = 0x65, _bigE = 0x45;

/// So long is a line without a length, or its round end would not be painted everywhere.
const _dash = 0.01;

Path outlineOf(String drawing) {
  final path = Path(), all = drawing.length;
  var i = 0, command = 0, x = 0.0, y = 0.0, startX = 0.0, startY = 0.0;

  bool hasNumber() {
    while (i < all) {
      final sign = drawing.codeUnitAt(i);
      if (sign != 0x20 && sign != 0x2c && sign != 0x0a) return sign == _minus || sign == _plus || sign == _dot || (sign >= _zero && sign <= _nine);
      i++;
    }
    return false;
  }

  double next() {
    if (!hasNumber()) throw FormatException('no drawing', drawing, i);
    final from = i++;
    var hasDot = drawing.codeUnitAt(from) == _dot;
    for (; i < all; i++) {
      final sign = drawing.codeUnitAt(i);
      if (sign >= _zero && sign <= _nine) continue;
      if (sign == _dot && !hasDot) {
        hasDot = true;
      } else if (sign == _e || sign == _bigE) {
        hasDot = true;
        final after = drawing.codeUnitAt(i + 1);
        if (after == _minus || after == _plus) i++;
      } else {
        break;
      }
    }
    return double.parse(drawing.substring(from, i));
  }

  while (true) {
    if (!hasNumber()) {
      if (i >= all) return path;
      command = drawing.codeUnitAt(i++);
      if (command == 0x7a || command == 0x5a) {
        path.close();
        (x, y) = (startX, startY);
        continue;
      }
    }
    final isNear = command >= 0x61, fromX = isNear ? x : 0.0, fromY = isNear ? y : 0.0;
    void lineTo(double toX, double toY) {
      final isDot = toX == x && toY == y;
      (x, y) = (toX, toY);
      path.lineTo(isDot ? x + _dash : x, y);
    }

    switch (command | 0x20) {
      case 0x6d: // m
        (x, y) = (fromX + next(), fromY + next());
        (startX, startY) = (x, y);
        path.moveTo(x, y);
        // More numbers after it are lines.
        command = isNear ? 0x6c : 0x4c;
      case 0x6c: // l
        lineTo(fromX + next(), fromY + next());
      case 0x68: // h
        lineTo(fromX + next(), y);
      case 0x76: // v
        lineTo(x, fromY + next());
      case 0x63: // c
        final x1 = fromX + next(), y1 = fromY + next(), x2 = fromX + next(), y2 = fromY + next();
        (x, y) = (fromX + next(), fromY + next());
        path.cubicTo(x1, y1, x2, y2, x, y);
      case 0x71: // q
        final x1 = fromX + next(), y1 = fromY + next();
        (x, y) = (fromX + next(), fromY + next());
        path.quadraticBezierTo(x1, y1, x, y);
      case 0x61: // a
        final radius = Radius.elliptical(next(), next()), turn = next(), isLarge = next() != 0, isClockwise = next() != 0;
        (x, y) = (fromX + next(), fromY + next());
        path.arcToPoint(Offset(x, y), radius: radius, rotation: turn, largeArc: isLarge, clockwise: isClockwise);
      default:
        throw FormatException('no drawing', drawing, i);
    }
  }
}
