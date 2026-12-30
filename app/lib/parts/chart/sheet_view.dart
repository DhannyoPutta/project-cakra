// A table to read, also for a screen reader. A cell can also be a bar, a small histogram or a
// colour, and says more when the pointer or an arrow key comes to it.

import 'dart:math';

import 'package:flutter/widgets.dart';

import '../../look/theme.dart';
import '../../look/wear.dart';
import 'figure.dart' hide Paint;
import 'letters.dart' show paperOf;
import 'numbers.dart' show most;
import 'pieces.dart';
import 'pointing.dart';
import 'sheet.dart';
import 'words.dart' show valueWords;

class SheetView extends StatelessWidget {
  const SheetView({super.key, required this.sheet, required this.title});
  final Sheet sheet;
  final String title;

  @override
  Widget build(BuildContext context) => Pointing(
    of: sheet.json, words: 'Table: $title', keys: () => keysOf(sheet), tell: (key) => tellOf(sheet, key),
    builder: (context, room) => _Table(sheet: sheet, room: room),
  );
}

/// What has more letters than this can go on below.
const _longest = 14;

/// As narrow as a cell with such words or with a bar can get, and as wide as any.
const _leastLong = 90.0, _leastBar = 60.0, _widest = 420.0;

/// So much of a table are its bars.
const _bar = 0.52;
const _histogram = Size(96, 22);

/// Between two cells that have colours.
const _gap = Shapes.lineChosen;

class _Table extends StatelessWidget {
  const _Table({required this.sheet, required this.room});
  final Sheet sheet;
  final double room;

  @override
  Widget build(BuildContext context) {
    final look = Look.of(context), colours = look.colours, paper = paperOf(colours);
    final heads = sheet.heads, rows = [for (final row in sheet.rows) (row: row, cells: row.cells)], written = sheetWritten(sheet);
    final hasHeads = heads.any((head) => head.name != '');
    final isTinted = rows.any((one) => one.cells.any((cell) => cell.is_ == 'amount')), paintOf = paintsOf(sheet, paper);
    final edge = isTinted ? null : BorderSide(color: colours.rowEdge, width: Shapes.line);
    TextStyle letters({Color? colour, bool isStrong = false}) =>
        look.words(size: Fonts.calm, line: Fonts.line, colour: colour, weight: isStrong ? Fonts.strong : Fonts.plain).copyWith(fontFeatures: const [FontFeature.tabularFigures()]);
    final plain = letters(), soft = letters(colour: colours.soft), strong = letters(isStrong: true);
    double paddingOf(int column) => (column > 0 ? Gaps.m : 0) + (isTinted ? Gaps.s : 0);
    String wordsIn(SheetCell cell) => switch (cell.is_) { 'value' => valueWords(cell.value, written), 'amount' => written(cell.number), 'empty' => 'empty', _ => '' };

    /// One cell. `at` is what the pointer can choose there.
    Widget cellOf(int column, Widget child, {bool isNumber = false, Color? back, String? at}) {
      final own = Padding(
        padding: EdgeInsets.fromLTRB(column > 0 ? Gaps.m : 0, Gaps.xs, isTinted ? Gaps.s : 0, Gaps.xs + (isTinted ? 0 : Shapes.line)),
        child: Align(alignment: isNumber ? Alignment.centerRight : Alignment.centerLeft, widthFactor: 1, heightFactor: 1, child: child),
      );
      final inside = back == null ? own : DecoratedBox(decoration: BoxDecoration(color: back, borderRadius: BorderRadius.circular(Shapes.roundWell)), child: own);
      final placed = at == null ? inside : Spoken(at, child: inside);
      return isTinted ? Padding(padding: const EdgeInsets.only(right: _gap, bottom: _gap), child: placed) : placed;
    }

    Widget wordsOf(String words, TextStyle style, {bool isNumber = false, bool isWhole = false}) =>
        Text(_opened(words), semanticsLabel: words, style: style, softWrap: !isWhole, textAlign: isNumber ? TextAlign.right : TextAlign.left);

    final wide = _widthsOf(heads.length, room - (isTinted ? _gap * heads.length : 0), [
      if (hasHeads) [for (final (i, head) in heads.indexed) _needOf(head.name, soft, paddingOf(i), isHead: true)],
      for (final (:row, :cells) in rows)
        [
          _needOf(row.name, row.kind == 'all' ? strong : plain, paddingOf(0)),
          for (final (i, cell) in cells.indexed)
            switch (cell.is_) {
              'bins' => (least: _histogram.width + paddingOf(i + 1), most: _histogram.width + paddingOf(i + 1), isBar: false),
              'bar' => (least: _leastBar, most: _leastBar, isBar: true),
              _ => _needOf(wordsIn(cell), cell.is_ == 'value' && cell.weight == 'strong' ? strong : plain, paddingOf(i + 1), canBreak: cell.is_ == 'value'),
            },
        ],
    ]);

    Widget inside(SheetCell cell, String at, {required bool isNumber}) => switch (cell.is_) {
      'none' => const SizedBox(),
      'bar' => SizedBox(
        height: 9, width: double.infinity,
        child: CustomPaint(painter: _BarPainter(cell.from, cell.to, colours.seriesBlue)),
      ),
      'bins' => Semantics(
        image: true, label: 'A small histogram', child: CustomPaint(size: _histogram, painter: _BinsPainter(cell.bins, at, colours.seriesBlue)),
      ),
      'empty' => wordsOf('empty', soft, isNumber: isNumber),
      'amount' => wordsOf(wordsIn(cell), plain.copyWith(color: paper.show(paintOf(cell).ink)), isNumber: isNumber),
      _ => wordsOf(wordsIn(cell), switch (cell.weight) { 'soft' => soft, 'strong' => strong, _ => plain }, isNumber: isNumber, isWhole: !_isLong(wordsIn(cell))),
    };

    return Padding(
      padding: EdgeInsets.only(top: isTinted ? _gap : 0),
      child: Table(
        columnWidths: {for (final (i, one) in wide.indexed) i: FixedColumnWidth(one + (isTinted ? _gap : 0))},
        defaultVerticalAlignment: isTinted ? TableCellVerticalAlignment.intrinsicHeight : TableCellVerticalAlignment.middle,
        children: [
          if (hasHeads)
            TableRow(
              decoration: edge == null ? null : BoxDecoration(border: Border(bottom: edge)),
              children: [for (final (i, head) in heads.indexed) cellOf(i, wordsOf(head.name, soft, isNumber: head.isNumber), isNumber: head.isNumber)],
            ),
          for (final (row, (row: one, :cells)) in rows.indexed)
            TableRow(
              decoration: BoxDecoration(
                border: edge == null ? null : Border(bottom: edge),
                // The word at the end of such a row says the same.
                color: switch (one.kind) { 'changed' => colours.differs, 'gone' => colours.lineGone, 'new' => colours.lineNew, _ => null },
              ),
              children: [
                // Two columns without a line above them: the names explain the values.
                cellOf(0, wordsOf(one.name, one.kind == 'all' ? strong : hasHeads ? plain : soft, isWhole: !_isLong(one.name))),
                for (var i = 1; i < heads.length; i++)
                  if (cells.elementAtOrNull(i - 1) case final cell?)
                    cellOf(
                      i, inside(cell, keyOf(row, i - 1), isNumber: heads[i].isNumber), isNumber: heads[i].isNumber,
                      back: cell.is_ == 'amount' ? paper.show(paintOf(cell).fill) : null, at: cell.said == null ? null : keyOf(row, i - 1),
                    )
                  else
                    const SizedBox(),
              ],
            ),
        ],
      ),
    );
  }
}

/// A day such as 2026-01-31 can go on below after each line in it. The sign for that is not seen.
String _opened(String words) => words.replaceAll(_betweenNumbers, '-\u200b');
final _betweenNumbers = RegExp(r'(?<=\d)-(?=\d)'), _places = RegExp('[ \u200b]|(?<=[a-zA-Z]-)');

bool _isLong(String words) => words.length > _longest;

/// How wide a cell has to be, and how wide it is on one line.
typedef _Need = ({double least, double most, bool isBar});

_Need _needOf(String words, TextStyle style, double padding, {bool isHead = false, bool canBreak = true}) {
  if (words == '') return (least: padding, most: padding, isBar: false);
  double wideOf(String words) {
    final painter = TextPainter(text: TextSpan(text: words, style: style), textDirection: TextDirection.ltr)..layout();
    final wide = painter.width.ceilToDouble() + padding;
    painter.dispose();
    return wide;
  }

  final whole = min(_widest, wideOf(words));
  if (canBreak && _isLong(words)) return (least: _leastLong, most: max(_leastLong, whole), isBar: false);
  // The painter knows how wide the longest word is, but takes a day for a single one.
  return (least: isHead ? _opened(words).split(_places).map(wideOf).fold(0, max) : whole, most: whole, isBar: false);
}

/// How wide each column gets, as a browser does it: what is left over goes to the columns as they
/// need it, and where there is too little, those that can get narrower do.
List<double> _widthsOf(int columns, double room, List<List<_Need>> rows) {
  final needs = [
    for (var i = 0; i < columns; i++)
      rows.map((row) => row.elementAtOrNull(i)).nonNulls.fold<_Need>(
        (least: 0, most: 0, isBar: false), (all, one) => (least: max(all.least, one.least), most: max(all.most, one.most), isBar: all.isBar || one.isBar),
      ),
  ];
  double sum(double Function(_Need one) of, {bool hasBars = true}) => needs.fold(0, (all, one) => all + (one.isBar && !hasBars ? 0 : of(one)));
  final leastOthers = sum((one) => one.least, hasBars: false), mostOthers = sum((one) => one.most, hasBars: false), bars = needs.where((one) => one.isBar).length;
  final leastAll = sum((one) => one.least);
  // One that is wider than its room scrolls.
  if (room <= leastAll) return [for (final one in needs) one.least];
  final barWide = bars == 0 ? 0.0 : max(_leastBar, min(_bar * room / bars, (room - leastOthers) / bars)), free = room - bars * barWide;
  return [
    for (final one in needs)
      if (one.isBar) barWide
      else if (free >= mostOthers) mostOthers == 0 ? free / columns : one.most * free / mostOthers
      else one.least + (one.most - one.least) * (free - leastOthers) / max(1e-9, mostOthers - leastOthers),
  ];
}

class _BarPainter extends CustomPainter {
  const _BarPainter(this.from, this.to, this.colour);
  final double from, to;
  final Color colour;

  @override
  void paint(Canvas canvas, Size size) => canvas.drawRRect(
    RRect.fromLTRBR(from * size.width, 0, to * size.width, size.height, const Radius.circular(Shapes.roundBar)), Paint()..color = colour,
  );

  @override
  bool shouldRepaint(_BarPainter old) => old.from != from || old.to != to || old.colour != colour;
}

/// A small histogram. The arrow keys say each of its bars.
class _BinsPainter extends Pieced implements Places {
  _BinsPainter(this.bins, this.at, this.colour);
  final List<Item> bins;
  final String at;
  final Color colour;
  late final _slot = _histogram.width / max(bins.length, 7);

  @override
  late final List<Piece> pieces = () {
    final values = [for (final bin in bins) bin.value], highest = values.isEmpty ? 1.0 : most(values), all = highest == 0 ? 1.0 : highest, high = _histogram.height;
    return [
      for (final (i, value) in values.indexed)
        // Also one row among thousands can be seen.
        if (value != 0) BoxPiece((x: i * _slot, y: high - max(1, value / all * high), wide: _slot - 1, high: max(1, value / all * high)), fill: colour),
    ];
  }();

  @override
  String? keyAt(Offset place) {
    final i = (place.dx / _slot).floor();
    return i >= 0 && i < bins.length ? '$at-$i' : null;
  }

  @override
  Rect? placeOf(String key) {
    if (!key.startsWith('$at-')) return null;
    return Rect.fromLTWH(int.parse(key.substring(at.length + 1)) * _slot, 0, _slot, _histogram.height);
  }

  @override
  bool shouldRepaint(_BinsPainter old) => !identical(old.bins, bins) || old.colour != colour;
}
