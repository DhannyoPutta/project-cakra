// Which part of the board can be seen, and how large. A point of the board is at
// `point * zoom + at` in the window. Knows nothing of widgets.

import 'dart:math';
import 'dart:ui';

typedef View = ({Offset at, double zoom});

const View start = (at: Offset.zero, zoom: 1);
const smallest = 0.1, largest = 2.0;

/// Below this, the small words on a card cannot be read, and it shows only a few large ones.
const _whole = 0.5;
bool isSimple(View view) => view.zoom < _whole;

/// Air around the cards if all are shown, in pixels of the window.
const _edge = 20.0;

Offset toBoard(View view, Offset at) => (at - view.at) / view.zoom;
Offset toWindow(View view, Offset at) => at * view.zoom + view.at;
Rect boxInWindow(View view, Rect box) => toWindow(view, box.topLeft) & (box.size * view.zoom);

/// The part of the board that a window of this size shows.
Rect seenIn(View view, Size size) => toBoard(view, Offset.zero) & (size / view.zoom);

View moved(View view, Offset by) => (at: view.at + by, zoom: view.zoom);

/// Makes the board larger or smaller, and keeps the given point of the window in place.
View zoomed(View view, double factor, Offset at) {
  final zoom = (view.zoom * factor).clamp(smallest, largest);
  return (at: at - toBoard(view, at) * zoom, zoom: zoom);
}

/// Shows all boxes in the middle, never larger than 100%.
View showingAll(Iterable<Rect> boxes, Size size) {
  if (boxes.isEmpty) return start;
  final all = boxes.reduce((one, other) => one.expandToInclude(other));
  final zoom = min((size.width - 2 * _edge) / all.width, (size.height - 2 * _edge) / all.height).clamp(smallest, 1.0);
  final at = size.center(Offset.zero) - all.center * zoom;
  return (at: Offset((at.dx + 0.5).floorToDouble(), (at.dy + 0.5).floorToDouble()), zoom: zoom);
}

/// Moves as little as possible until the box can be seen.
View revealing(View view, Rect box, Size size) {
  final own = boxInWindow(view, box);
  double by(double from, double length, double space) {
    final before = _edge - from, after = from + length - (space - _edge);
    // If it is larger than the window, its start counts.
    if (before > 0 || length > space - 2 * _edge) return before;
    return after > 0 ? -after : 0;
  }

  final far = Offset(by(own.left, own.width, size.width), by(own.top, own.height, size.height));
  return far == Offset.zero ? view : moved(view, far);
}

/// How far the board moves so that most cards stay where they are in the window. One that is
/// new or goes can move all others, because their places follow from each other.
Offset shiftOfMost(Map<String, Offset> before, Map<String, Offset> now) {
  final counts = <Offset, int>{};
  var all = 0;
  for (final MapEntry(key: name, value: at) in now.entries) {
    final old = before[name];
    if (old == null) continue;
    all += 1;
    counts.update(old - at, (times) => times + 1, ifAbsent: () => 1);
  }
  return counts.entries.where((one) => one.value > all / 2).firstOrNull?.key ?? Offset.zero;
}

/// Whether every box can be seen as a whole.
bool showsEach(View view, Iterable<Rect> boxes, Size size) => boxes.every((box) {
  final own = boxInWindow(view, box);
  return own.left >= 0 && own.top >= 0 && own.right <= size.width && own.bottom <= size.height;
});
