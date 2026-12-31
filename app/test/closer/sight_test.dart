import 'package:cakrawala_app/closer/plane/cells.dart';
import 'package:cakrawala_app/closer/plane/sight.dart';
import 'package:cakrawala_app/look/themes/dark.dart';
import 'package:flutter/painting.dart';
import 'package:flutter_test/flutter_test.dart';

import 'planes.dart';

const _room = Size(800, 500);

void main() {
  test('all of a plane fits first, and a very long one fills the room', () {
    final square = Sight(rows: 100, columns: 100)..room = _room;
    expect((square.cell, square.box), (const Size(5, 5), const Rect.fromLTWH(150, 0, 500, 500)));
    final long = Sight(rows: 100000, columns: 4)..room = _room;
    expect(long.cell, const Size(144, 0.005));
    final scan = Sight(rows: 100, columns: 100, ratio: 3, isTrue: true)..room = _room;
    expect(scan.cell.height / scan.cell.width, closeTo(3, 1e-9));
  });

  test('what is under the pointer stays there, and nothing beside the plane is seen', () {
    final sight = Sight(rows: 1000, columns: 1000)..room = _room;
    const at = Offset(300, 200);
    final before = sight.cellUnder(at);
    sight.zoomAt(20, at);
    expect(sight.cellUnder(at), before);
    sight.move(const Offset(1e6, 1e6));
    expect(sight.box.topLeft, Offset.zero);
    sight.move(const Offset(-1e6, -1e6));
    expect(sight.box.right, closeTo(800, 1e-6));
    expect(sight.shows(999, 999), true);
  });

  test('a scan has its first row at the bottom, and all ways there and back agree', () {
    final sight = Sight(rows: 40, columns: 30, isTrue: true, isUpward: true, isBackward: true)..room = _room;
    for (final (row, column) in [(0, 0), (39, 29), (7, 21)]) {
      expect(sight.cellUnder(sight.rectOf(row, row + 1, column, column + 1).center), (row: row, column: column));
    }
    expect(sight.rectOf(0, 1, 0, 1).bottomRight, sight.box.bottomRight);
    sight
      ..zoomAt(3, Offset.zero)
      ..bring(2, 28);
    expect(sight.shows(2, 28), true);
    final (:fromRow, :toRow, :fromColumn, :toColumn) = sight.seen();
    expect((fromRow >= 0 && toRow <= 40 && fromRow <= 2 && toRow > 2, fromColumn <= 28 && toColumn > 28), (true, true));
  });

  test('a cell is brought near enough to read it', () {
    final sight = Sight(rows: 5000, columns: 3000)..room = _room;
    sight.bring(4999, 0, isNear: true);
    expect((sight.isReadable, sight.shows(4999, 0)), (true, true));
  });

  test('numbers get a colour, and what is no number gets none', () {
    final made = Made([1, 4], (at) => [-1.0, double.nan, 0.5, 2.0][at[1]]);
    final said = made.read({'is': 'window', 'of': {'down': 0, 'across': 1, 'at': [0, 0]}, 'rows': [0, 1], 'columns': [0, 4], 'most': [9, 9], 'mean': false}, false)!;
    final cells = Cells(said as Map<String, dynamic>, rows: 1, columns: 4);
    final shade = Shade(from: -1, to: 2, usual: 0, hasMiddle: true, pick: 'far', colours: dark.colours), points = shade.paint(cells);
    expect(points[7], 0, reason: 'one looks through it');
    expect(points.sublist(12, 15), [for (final part in [dark.colours.seriesBlue.r, dark.colours.seriesBlue.g, dark.colours.seriesBlue.b]) (part * 255).round()]);
    expect(points[0], greaterThan(points[2]), reason: 'below nothing it is more red than blue');
  });

  test('the numbers in a cell are short', () {
    expect([for (final one in [0.0, 12.0, -0.1234567, 0.0123456, 1234567.0, 1e-9, 99999.0, double.nan, double.negativeInfinity]) cellWords(one)],
      ['0', '12', '-0.123', '0.012', '1.2M', '1e-9', '99999', 'NaN', '-∞']);
  });
}
