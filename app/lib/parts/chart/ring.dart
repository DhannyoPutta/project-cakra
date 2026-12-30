// A ring with the share of each group, and their names beside it.

import 'dart:math' as math;

import 'figure.dart';
import 'format.dart';
import 'numbers.dart';
import 'paper.dart';
import 'plot.dart';
import 'signs.dart';
import 'words.dart';

/// Lower than most charts, unless somebody wants it higher.
const _height = 152.0, _edge = 13.0;

/// Of its half, how thick the ring is.
const _thick = 0.35;

/// Between two parts, as an angle.
const _gap = 0.02;
const _row = 28.0, _smallest = 46.0;

/// All that is neither ring nor name: its edge, the dots, the shares and what is between them.
const _beside = 17.0 + 32 + 12 + 34 + 18;
const _full = 2 * math.pi;

Drawing ringOf(Chart chart, Mark mark, Paper paper, double width, double usual) {
  final series = chart.series, finish = chart.finish, slices = mark.items('slices'), all = mark.number('all');
  if (slices.isEmpty || all <= 0) return nothing;
  final written = finish.format == null ? numberWords : numberFormat(finish.format!);
  final height = math.max(finish.height == null ? _height : usual, slices.length * _row);
  Series? seriesOf(Item slice) => slice.series < series.length ? series[slice.series] : null;
  // Smaller if the names need the room, but not so small that nobody can compare the parts.
  final names = paper.widestOf([for (final slice in slices) seriesOf(slice)?.name ?? '']);
  final outer = least([height / 2 - _edge, width * 0.2, math.max(_smallest, (width - names - _beside) / 2)]), inner = outer * (1 - _thick);
  final middle = (x: outer + 17, y: height / 2), left = middle.x + outer + math.min(47, width * 0.1);

  var end = -_full / 4;
  final parts = [
    for (final (i, slice) in slices.indexed)
      () {
        final from = end;
        end += slice.value / all * _full;
        final gap = slices.length > 1 ? math.min(_gap, (end - from) / 4) : 0.0;
        return (
          slice: slice, from: from, to: end, y: middle.y + (i - slices.length / 2) * _row, path: _sector(middle, outer, inner, from + gap, end - gap),
          colour: inkOf(seriesOf(slice)?.colour ?? 'grey'), name: seriesOf(slice)?.name ?? '',
        );
      }(),
  ];
  final total = written(all);
  // In the middle there is room for a few letters.
  final room = inner * 1.7, inMiddle = paper.wideOf(total) > room ? write(all, isShort: true, digits: 1) : total;
  return Plot(
    width: width, height: height,
    labels: [
      Label(middle.x, middle.y - 2, inMiddle, 'middle', ink: 'text'),
      Label(middle.x, middle.y + 14, paper.cutTo(mark.name, room), 'middle'),
      for (final one in parts)
        if (shortPercentWords(one.slice.value / all * 100) case final share) ...[
          Label(left + 12, one.y + _row / 2 + 4.5, paper.cutTo(one.name, width - left - 18 - paper.wideOf(share) - apart), 'start'),
          Label(width - 6, one.y + _row / 2 + 4.5, share, 'end', isClear: true),
        ],
    ],
    shapes: [for (final one in parts) Drawn('bars', one.path + circlePath((x: left, y: one.y + _row / 2), 5), colour: one.colour)],
    hits: () => [
      for (final one in parts)
        Hit(
          area: boxAt(0, 0, width, height),
          isIn: (x, y) {
            if (x >= left - 8) return y >= one.y && y < one.y + _row;
            final wide = x - middle.x, high = y - middle.y, far = math.sqrt(wide * wide + high * high), angle = math.atan2(high, wide);
            // The first one begins at the top.
            final turned = angle < -_full / 4 ? angle + _full : angle;
            return far >= inner - 1 && far <= outer + 1 && turned >= one.from && turned <= one.to;
          },
          at: (x: middle.x + outer * math.cos((one.from + one.to) / 2), y: middle.y + outer * math.sin((one.from + one.to) / 2)),
          choose: () => ChosenPath(one.path), tell: () => (head: one.name, rows: factsOf(one.slice.said, written)),
        ),
    ],
  );
}

/// A part of a ring, from one angle to another one.
String _sector(Spot middle, double outer, double inner, double from, double to) {
  String at(double r, double angle) => spot(middle.x + r * math.cos(angle), middle.y + r * math.sin(angle));
  // An arc cannot end where it begins, so a whole ring has two halves.
  if (to - from > _full - 1e-6) return _sector(middle, outer, inner, from, from + _full / 2) + _sector(middle, outer, inner, from + _full / 2, from + _full - 1e-6 * 2);
  final isLarge = to - from > _full / 2 ? 1 : 0, far = plain(outer), near = plain(inner);
  return 'M${at(outer, from)}A$far,$far 0 $isLarge 1 ${at(outer, to)}L${at(inner, to)}A$near,$near 0 $isLarge 0 ${at(inner, from)}Z';
}
