// The small pictures below a large number: a line without anything beside it, and a bar that
// fills up to a goal.

import '../../core/door.dart';
import '../../look/theme.dart';
import 'axes.dart';
import 'figure.dart';
import 'numbers.dart';
import 'paper.dart';
import 'paths.dart';
import 'plot.dart';
import 'words.dart';

const _lineHigh = 34.0, _barHigh = 14.0;

Plot? trailOf(Json line, String name, double width, [Written written = numberWords]) {
  final points = pointsIn(line['points']), there = [for (final (at, value) in points) if (value != null) (at, value)];
  if (there.length < 2) return null;
  final values = there.map((point) => point.$2);
  final xOf = scaleOf(points.first.$1, points.last.$1, 3, width - 5), yOf = scaleOf(least(values), most(values), _lineHigh - 5, 5);
  final nameOf = wordsAt(Scaled(line['across'] as Json), [for (final (at, _) in points) at]);
  final colour = inkOf('blue'), last = there.last;
  return Plot(
    width: width, height: _lineHigh, right: 0, reach: Reach.line,
    shapes: [Drawn('line', linePath(points, xOf, yOf), colour: colour), Drawn('far', 'M${plain(xOf(last.$1))},${plain(yOf(last.$2))}h0', colour: colour)],
    hits: () => [
      for (final (i, (at, value)) in there.indexed)
        () {
          final x = xOf(at), left = i == 0 ? 0.0 : (xOf(there[i - 1].$1) + x) / 2, right = i == there.length - 1 ? width : (xOf(there[i + 1].$1) + x) / 2;
          return Hit(
            area: boxAt(left, 0, right - left, _lineHigh), at: (x: x, y: yOf(value)), choose: () => ChosenDot(colour),
            tell: () => (head: nameOf(at, true), rows: [fact(name, written(value))]),
          );
        }(),
    ],
  );
}

Plot goalOf(double value, double goal, String name, double width, [Written written = numberWords]) {
  final share = value / goal, done = boxAt(0, 3, width * (share.isNaN ? 0 : share.clamp(0.0, 1.0)), 8);
  return Plot(
    width: width, height: _barHigh, right: 0,
    shapes: [
      Drawn('bars', block(boxAt(0, 3, width, 8), Shapes.roundTrack), colour: 'track'),
      if (done.wide > 0) Drawn('bars', block(done, Shapes.roundTrack), colour: inkOf('blue')),
    ],
    hits: () => [
      Hit(
        area: boxAt(0, 0, width, _barHigh), at: (x: done.wide, y: 0), choose: () => ChosenBox(done),
        tell: () => (head: name, rows: rowsOf(Said.of('Reached', {'count': value, 'all': goal, 'of': 'goal', 'is_amount': true}), written)),
      ),
    ],
  );
}
