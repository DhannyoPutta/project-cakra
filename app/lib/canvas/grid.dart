// The grid of the board (D15). Cards stand on whole squares and keep one square of air
// between them. Knows nothing of widgets.

import 'dart:math';
import 'dart:ui';

/// The side of a square, in pixels at 100%.
const square = 20.0;

double _down(double value) => (value / square).floorToDouble() * square + 0.0;
double _up(double value) => (value / square).ceilToDouble() * square + 0.0;

/// The nearest place where grid lines cross.
Offset snap(Offset point) => Offset(_down(point.dx + square / 2), _down(point.dy + square / 2));

/// Whether two boxes are closer than one square.
bool areTooClose(Rect one, Rect other) =>
    one.left < other.right + square && other.left < one.right + square && one.top < other.bottom + square && other.top < one.bottom + square;

/// The free place on the grid that is nearest to the box.
///
/// It is the place itself, or it touches the air around another card from the left, the
/// right, above or below. So only those lines have to be tried, the nearest ones first.
Offset freePlace(Rect box, List<Rect> others) {
  final wanted = snap(box.topLeft);
  List<double> lines(double at, double size, (double, double) Function(Rect other) sides) {
    final tried = {at};
    for (final other in others) {
      final (start, end) = sides(other);
      tried
        ..add(_down(start - square - size))
        ..add(_up(end + square));
    }
    // Of two that are as near, the one that was found first, as `sort` in Dart does not promise.
    final found = [...tried.indexed]..sort((a, b) {
      final by = (a.$2 - at).abs().compareTo((b.$2 - at).abs());
      return by == 0 ? a.$1 - b.$1 : by;
    });
    return [for (final (_, line) in found) line];
  }

  final columns = lines(wanted.dx, box.width, (other) => (other.left, other.right));
  final rows = lines(wanted.dy, box.height, (other) => (other.top, other.bottom));
  var best = wanted, distance = double.infinity;
  for (final x in columns) {
    if ((x - wanted.dx).abs() >= distance) break;
    // Only these can be in the way there. With many cards, most are somewhere else.
    final near = [for (final other in others) if (x < other.right + square && other.left < x + box.width + square) other];
    for (final y in rows) {
      final far = (Offset(x, y) - wanted).distance;
      if (far >= distance) break;
      final at = Offset(x, y) & box.size;
      if (!near.any((other) => areTooClose(at, other))) {
        (best, distance) = (Offset(x, y), far);
        break;
      }
    }
  }
  return best;
}

/// Exactly where the box is, if it may stand between the lines and nothing is too close.
Offset nearestPlace(Rect box, List<Rect> others, {required bool isSnapping}) {
  // Places are saved in hundredths of a square, so a touch too close is close enough.
  final inner = box.deflate(0.2);
  return isSnapping || others.any((other) => areTooClose(inner, other)) ? freePlace(box, others) : box.topLeft;
}

enum Direction {
  left(Offset(-square, 0)),
  right(Offset(square, 0)),
  up(Offset(0, -square)),
  down(Offset(0, square));

  const Direction(this.way);
  final Offset way;
}

/// Goes some squares in a direction, and on past any card that is in the way.
Offset step(Rect box, Direction direction, int squares, List<Rect> others, {bool isSnapping = true}) {
  var at = isSnapping ? snap(box.topLeft) : box.topLeft, left = squares;
  do {
    at += direction.way;
    left -= 1;
  } while (left > 0 || others.any((other) => areTooClose(at & box.size, other)));
  return at;
}

typedef Line = ({Offset from, Offset to});

/// The lines that show which cards a box is level with: one down and one across.
List<Line> levelWith(Rect box, List<Rect> others) {
  final below = [for (final other in others) if (other.left == box.left) other];
  final beside = [for (final other in others) if (other.top == box.top) other];
  return [
    if (below.isNotEmpty)
      (from: Offset(box.left, [box, ...below].map((one) => one.top).reduce(min)), to: Offset(box.left, [box, ...below].map((one) => one.bottom).reduce(max))),
    if (beside.isNotEmpty)
      (from: Offset([box, ...beside].map((one) => one.left).reduce(min), box.top), to: Offset([box, ...beside].map((one) => one.right).reduce(max), box.top)),
  ];
}
