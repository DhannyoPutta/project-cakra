// Two versions next to each other: the lines of a file, the rows of a table, or two values.

import 'dart:math';

import 'package:flutter/widgets.dart';

import '../look/theme.dart';
import '../look/wear.dart';
import '../named.dart';
import '../parts/hint.dart';
import '../parts/list.dart' show wideOf;
import '../pieces.dart';
import '../state.dart';
import 'different.dart';

/// What the two are called above their values.
typedef BothNames = ({String before, String now});

/// The lines of a file, each with a sign that says which version has it.
class FileLines extends StatelessWidget {
  const FileLines(this.lines, {super.key});
  final List<FileLine> lines;

  @override
  Widget build(BuildContext context) {
    final look = Look.of(context), colours = look.colours, style = look.words(size: Fonts.point, line: 1.55 * Fonts.point, isCode: true);
    return Container(
      padding: const EdgeInsets.symmetric(vertical: Gaps.s),
      decoration: BoxDecoration(color: colours.well, borderRadius: BorderRadius.circular(Shapes.roundWell)),
      child: Column(crossAxisAlignment: CrossAxisAlignment.stretch, mainAxisSize: MainAxisSize.min, children: [
        for (final line in lines)
          Semantics(
            container: true, label: '${line.read ?? ''}${line.text}', excludeSemantics: true,
            child: Container(
              color: switch (line.is_) { 'gone' => colours.lineGone, 'new' => colours.lineNew, _ => null },
              padding: const EdgeInsets.symmetric(horizontal: Gaps.m),
              child: DefaultTextStyle(
                style: style.copyWith(color: switch (line.is_) { 'cut' => colours.soft, 'more' => colours.note, _ => null }),
                // Long lines go on below, so that nobody misses their end.
                child: Row(crossAxisAlignment: CrossAxisAlignment.start, children: [Text('${line.sign} '), Expanded(child: Text(apart(line.text)))]),
              ),
            ),
          ),
      ]),
    );
  }
}

/// How a result differs, as what stands in a `Box`. `pictures` are both of a chart, if somebody has
/// them.
List<Widget> differentOf(BuildContext context, Difference other, BothNames names, {Widget? pictures}) {
  final look = Look.of(context), soft = look.words(size: Fonts.calm, line: Fonts.line, colour: look.colours.soft);
  final lines = pictures == null ? other.lines : null, words = pictures == null ? other.words : '', more = other.more;
  return [
    ?pictures,
    if (other.is_ == 'table' && other.rows.isNotEmpty) _Rows(other, names),
    if (other.is_ == 'values')
      ValuesTable([TwoValues({'step': other.step, 'result': other.result ?? 'output', 'before': other.before, 'now': other.now, 'is_same': false})], names),
    if (lines != null) FileLines(lines),
    if (lines != null && more > 0) Text('${count(more, 'more line')} ${more == 1 ? 'is' : 'are'} different.', style: soft),
    if (words.isNotEmpty) Text(sentence(words), style: soft),
    for (final note in other.notes) Named(sentence(note), style: soft),
  ];
}

/// Without words, something is missing: `none` says what.
typedef _Cell = ({String? words, String none, String? hint, String? tone});

/// Some of the rows that differ. A single column stands under the names of the two versions.
class _Rows extends StatelessWidget {
  const _Rows(this.other, this.names);
  final Difference other;
  final BothNames names;

  @override
  Widget build(BuildContext context) {
    final key = other.key, columns = other.columns, isOne = columns.length == 1;
    _Cell cell(String? words, {String none = 'empty', String? hint}) => (words: words, none: none, hint: hint, tone: null);
    _Cell of(Cells? cells, int at) => cells == null ? cell(null, none: 'no row') : cell(cells[at]);
    return _Few(
      heads: [
        // Its name stands above both.
        if (!isOne)
          [for (final _ in key) cell(''), for (final (i, name) in columns.indexed) ...key.isEmpty && i == 0 ? [cell(name), cell('')] : [cell(''), cell(name)]],
        [for (final name in key) cell(name), for (final name in columns) ...[cell(names.before, hint: name), cell(names.now, hint: name)]],
      ],
      rows: [
        for (final row in other.rows)
          [for (var i = 0; i < key.length; i++) cell(row.key?[i]), for (var i = 0; i < columns.length; i++) ...[of(row.before, i), of(row.now, i)]],
      ],
    );
  }
}

/// Values of now that are other ones have the colour of something to notice.
class ValuesTable extends StatelessWidget {
  const ValuesTable(this.values, this.names, {super.key});
  final List<TwoValues> values;
  final BothNames names;

  @override
  Widget build(BuildContext context) {
    _Cell cell(String words, [String? tone]) => (words: words, none: '', hint: null, tone: tone);
    return _Few(
      heads: [[cell(''), cell(names.before), cell(names.now)]],
      rows: [for (final value in values)
        [cell(resultName(value.step, value.result), 'soft'), cell(value.before), cell(value.now, value.isSame ? null : 'note')]],
    );
  }
}

/// A small table, with its first column at the left and all others at the right.
class _Few extends StatefulWidget {
  const _Few({required this.heads, required this.rows});
  final List<List<_Cell>> heads, rows;

  @override
  State<_Few> createState() => _FewState();
}

class _FewState extends State<_Few> {
  final _scroll = ScrollController();

  /// A longer value is cut.
  static const _most = 420.0;

  @override
  void dispose() {
    _scroll.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final look = Look.of(context), colours = look.colours, scaler = MediaQuery.textScalerOf(context);
    final plain = look.words(size: Fonts.point, line: Fonts.line).copyWith(fontFeatures: const [FontFeature.tabularFigures()]),
          soft = plain.copyWith(color: colours.soft);
    final _Few(:heads, :rows) = widget;
    final many = heads.last.length;
    double roomBefore(int column) => column == 0 ? 0 : Gaps.l;
    final wide = [
      for (var column = 0; column < many; column++)
        roomBefore(column) + min(_most, [for (final row in [...heads, ...rows]) wideOf(row[column].words ?? row[column].none, plain, scaler)].reduce(max)),
    ];
    final all = wide.reduce((one, other) => one + other);
    Widget shown(_Cell cell, int column, {required bool isHead}) {
      final (:words, :none, :hint, :tone) = cell;
      final said = Text(
        apart(words ?? none), maxLines: 1, softWrap: false, overflow: TextOverflow.ellipsis,
        style: words == null || isHead ? soft : tone == null ? plain : plain.copyWith(color: look.tone(tone)),
      );
      return Container(
        padding: EdgeInsets.fromLTRB(roomBefore(column), Gaps.xs, 0, Gaps.xs), alignment: column == 0 ? Alignment.centerLeft : Alignment.centerRight,
        child: hint == null ? said : Hint(words: hint, child: said),
      );
    }

    return LayoutBuilder(builder: (context, room) {
      final share = max(1.0, room.maxWidth / all);
      final table = Table(
        columnWidths: {for (final (i, own) in wide.indexed) i: FixedColumnWidth(own * share)},
        children: [
          for (final (i, row) in [...heads, ...rows].indexed)
            TableRow(
              decoration: BoxDecoration(border: Border(bottom: BorderSide(color: colours.gridStrong, width: Shapes.line))),
              children: [
                for (final (column, cell) in row.indexed)
                  Padding(padding: const EdgeInsets.only(bottom: Shapes.line), child: shown(cell, column, isHead: i < heads.length)),
              ],
            ),
        ],
      );
      if (share > 1 || all <= room.maxWidth) return table;
      return RawScrollbar(
        controller: _scroll, thumbVisibility: true, thumbColor: colours.tagEdge, radius: const Radius.circular(Shapes.roundTrack), thickness: Shapes.roundTrack,
        child: SingleChildScrollView(controller: _scroll, scrollDirection: Axis.horizontal, padding: const EdgeInsets.only(bottom: Gaps.s), child: table),
      );
    });
  }
}
