// Reads a drawing as SVG writes it in `d`, for the signs of the theme.

import 'dart:math';
import 'dart:ui';

final _pieces = RegExp(r'([a-zA-Z])|(-?(?:\d+\.?\d*|\.\d+)(?:[eE][-+]?\d+)?)');
final _read = <String, Path>{};

/// Kept, so nobody may change it.
Path pathOf(String drawing) => _read[drawing] ??= _pathOf(drawing);

Path _pathOf(String drawing) {
  final path = Path();
  final pieces = [for (final found in _pieces.allMatches(drawing)) found[0]!];
  var at = Offset.zero, start = Offset.zero, i = 0, command = '';
  Offset? handle;
  double next() => double.parse(pieces[i++]);
  bool isWord(String piece) => RegExp(r'^[a-zA-Z]$').hasMatch(piece);
  while (i < pieces.length) {
    if (isWord(pieces[i])) {
      command = pieces[i++];
    } else if (command == 'm') {
      command = 'l';
    } else if (command == 'M') {
      command = 'L';
    }
    final isNear = command == command.toLowerCase(), from = isNear ? at : Offset.zero;
    Offset point() => from + Offset(next(), next());
    final kind = command.toLowerCase();
    Offset? left;
    switch (kind) {
      case 'm':
        at = start = point();
        path.moveTo(at.dx, at.dy);
      case 'l':
        at = point();
        path.lineTo(at.dx, at.dy);
      case 'h':
        at = Offset(from.dx + next(), at.dy);
        path.lineTo(at.dx, at.dy);
      case 'v':
        at = Offset(at.dx, from.dy + next());
        path.lineTo(at.dx, at.dy);
      case 'c' || 's':
        final one = kind == 'c' ? point() : handle == null ? at : at * 2 - handle;
        final two = point();
        at = point();
        left = two;
        path.cubicTo(one.dx, one.dy, two.dx, two.dy, at.dx, at.dy);
      case 'q' || 't':
        final one = kind == 'q' ? point() : handle == null ? at : at * 2 - handle;
        at = point();
        left = one;
        path.quadraticBezierTo(one.dx, one.dy, at.dx, at.dy);
      case 'a':
        final radius = Radius.elliptical(next(), next()), turn = next(), isLarge = next() != 0, isClockwise = next() != 0;
        at = point();
        path.arcToPoint(at, radius: radius, rotation: turn, largeArc: isLarge, clockwise: isClockwise);
      case 'z':
        path.close();
        at = start;
      default:
        throw FormatException('no drawing', drawing);
    }
    handle = left;
  }
  return path;
}

/// The same line in pieces, `[drawn, left out, …]`.
Path dashed(Path path, List<double> dashes) {
  final pieces = Path();
  for (final part in path.computeMetrics()) {
    var at = 0.0, i = 0;
    while (at < part.length) {
      final to = min(at + dashes[i % dashes.length], part.length);
      if (i.isEven) pieces.addPath(part.extractPath(at, to), Offset.zero);
      at = to;
      i++;
    }
  }
  return pieces;
}
