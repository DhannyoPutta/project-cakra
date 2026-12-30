// Reads a drawing as SVG writes it in `d`.

import 'dart:math';
import 'dart:ui';

final _read = <String, Path>{};

/// For the signs of the theme. Kept, so nobody may change it.
Path pathOf(String drawing) => _read[drawing] ??= readPath(drawing, onMistake: () => throw FormatException('no drawing', drawing));

/// For any drawing. It goes as far as the text can be read, as in a browser, and calls `onMistake` when
/// that is not the end. Each place is made larger and moved on the way, because a drawing can be so long
/// that a small place in it would be lost.
Path readPath(String drawing, {double across = 1, double down = 1, Offset at = Offset.zero, void Function()? onMistake}) {
  final path = Path();
  final reader = PathNumbers(drawing);
  var x = 0.0, y = 0.0, startX = 0.0, startY = 0.0, bendX = 0.0, bendY = 0.0, command = '', before = '', isOpen = false;
  double px(double x) => at.dx + x * across;
  double py(double y) => at.dy + y * down;
  // After a `z`, the next one starts where the last started.
  void open() {
    if (isOpen) return;
    path.moveTo(px(x), py(y));
    isOpen = true;
  }

  try {
    while (!reader.isDone) {
      final letter = reader.letter();
      if (letter != null) {
        command = letter;
      } else if (command.isEmpty || command == 'z' || command == 'Z') {
        throw const FormatException();
      } else {
        command = command == 'm' ? 'l' : command == 'M' ? 'L' : command;
      }
      final kind = command.toLowerCase(), isNear = command == kind, fromX = isNear ? x : 0.0, fromY = isNear ? y : 0.0;
      if (before.isEmpty && kind != 'm') throw const FormatException();
      double nextX() => fromX + reader.next();
      double nextY() => fromY + reader.next();
      switch (kind) {
        case 'm':
          (x, y) = (nextX(), nextY());
          (startX, startY) = (x, y);
          path.moveTo(px(x), py(y));
          isOpen = true;
        case 'l':
          open();
          (x, y) = (nextX(), nextY());
          path.lineTo(px(x), py(y));
        case 'h':
          open();
          x = nextX();
          path.lineTo(px(x), py(y));
        case 'v':
          open();
          y = nextY();
          path.lineTo(px(x), py(y));
        case 'c' || 's':
          final isSmooth = kind == 's', isAfter = before == 'c' || before == 's';
          final oneX = !isSmooth ? nextX() : isAfter ? 2 * x - bendX : x, oneY = !isSmooth ? nextY() : isAfter ? 2 * y - bendY : y;
          final twoX = nextX(), twoY = nextY(), toX = nextX(), toY = nextY();
          open();
          path.cubicTo(px(oneX), py(oneY), px(twoX), py(twoY), px(toX), py(toY));
          (bendX, bendY, x, y) = (twoX, twoY, toX, toY);
        case 'q' || 't':
          final isSmooth = kind == 't', isAfter = before == 'q' || before == 't';
          final oneX = !isSmooth ? nextX() : isAfter ? 2 * x - bendX : x, oneY = !isSmooth ? nextY() : isAfter ? 2 * y - bendY : y;
          final toX = nextX(), toY = nextY();
          open();
          path.quadraticBezierTo(px(oneX), py(oneY), px(toX), py(toY));
          (bendX, bendY, x, y) = (oneX, oneY, toX, toY);
        case 'a':
          final radius = Radius.elliptical(reader.next().abs() * across, reader.next().abs() * down);
          final turn = reader.next(), isLarge = reader.flag(), isClockwise = reader.flag();
          open();
          (x, y) = (nextX(), nextY());
          path.arcToPoint(Offset(px(x), py(y)), radius: radius, rotation: turn, largeArc: isLarge, clockwise: isClockwise);
        case 'z':
          path.close();
          (x, y) = (startX, startY);
          isOpen = false;
        default:
          throw const FormatException();
      }
      before = kind;
    }
  } on FormatException {
    onMistake?.call();
  }
  return path;
}

/// The numbers and letters of a drawing, one after the other. `1.5.5-3` are three numbers.
class PathNumbers {
  PathNumbers(this.text);
  final String text;
  int _at = 0;

  static final _number = RegExp(r'[-+]?(?:\d+\.?\d*|\.\d+)(?:[eE][-+]?\d+)?'), _letter = RegExp('[a-zA-Z]'), _between = RegExp(r'[\s,]*');

  /// A larger one is no place that anybody can see, and could not be drawn.
  static const most = 1e7;

  void _skip() {
    // Most numbers have one space before them.
    while (_at < text.length && text.codeUnitAt(_at) <= 0x2c) {
      final sign = text.codeUnitAt(_at);
      if (sign != 0x20 && sign != 0x2c && (sign < 9 || sign > 13)) return;
      _at++;
    }
    if (_at < text.length && text.codeUnitAt(_at) > 0x7f) _at = _between.matchAsPrefix(text, _at)!.end;
  }

  bool get isDone {
    _skip();
    return _at >= text.length;
  }

  String? letter() {
    _skip();
    if (_at >= text.length || !_letter.hasMatch(text[_at])) return null;
    return text[_at++];
  }

  double next() {
    _skip();
    final found = _number.matchAsPrefix(text, _at);
    if (found == null) throw const FormatException('no number');
    _at = found.end;
    return double.parse(found[0]!).clamp(-most, most);
  }

  /// `0` or `1`, which need no space after them.
  bool flag() {
    _skip();
    final sign = _at < text.length ? text[_at] : '';
    if (sign != '0' && sign != '1') throw const FormatException('no flag');
    _at++;
    return sign == '1';
  }
}

/// The same line in pieces, `[drawn, left out, …]`, from `start` on.
Path dashed(Path path, List<double> dashes, {double start = 0}) {
  final pieces = Path(), round = dashes.fold(0.0, (sum, one) => sum + one);
  if (round <= 0) return path;
  for (final part in path.computeMetrics()) {
    // The first piece may have begun before the line does.
    var at = -(start % round), i = 0;
    while (at < part.length) {
      final to = at + dashes[i % dashes.length];
      if (i.isEven && to > 0) pieces.addPath(part.extractPath(max(0, at), min(to, part.length)), Offset.zero);
      at = to;
      i++;
    }
  }
  return pieces;
}
