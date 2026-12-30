// A table to read: what the pointer finds in it, and how somebody wants it to look. Knows nothing of
// widgets.

import 'axes.dart';
import 'figure.dart';
import 'format.dart';
import 'look.dart';
import 'numbers.dart';
import 'paper.dart';
import 'scaled.dart' show rangeWords;
import 'words.dart';

/// Which cell, and in it which bar of a small histogram: `2-0-5`.
typedef Key = String;
Key keyOf(int one, [int? two, int? three]) => [one, ?two, ?three].join('-');

Written sheetWritten(Sheet sheet) => sheet.format == null ? numberWords : numberFormat(sheet.format!);

/// All that says more than what stands there, from left to right and then down.
List<Key> keysOf(Sheet sheet) => [
  for (final (row, one) in sheet.rows.indexed)
    for (final (at, cell) in one.cells.indexed)
      if (cell.is_ == 'bins') for (var i = 0; i < cell.bins.length; i++) keyOf(row, at, i)
      else if (cell.said != null) keyOf(row, at),
];

Told? tellOf(Sheet sheet, Key key) {
  final [row, at, ...rest] = key.split('-').map(int.parse).toList();
  final rows = sheet.rows;
  if (row >= rows.length || at >= rows[row].cells.length) return null;
  final name = rows[row].name, cell = rows[row].cells[at];
  if (cell.is_ == 'bins') {
    final bins = cell.bins, i = rest.firstOrNull ?? 0;
    if (i >= bins.length) return null;
    final bin = bins[i], across = cell.across;
    final words = across.is_ == 'time' ? [bin.from, bin.to].map((at) => wordsAt(across, const [])(at, true)).join(' to ') : rangeWords(bin.from, bin.to, across, (_, _) => '');
    return (head: '$name $words', rows: factsOf(bin.said));
  }
  final heads = sheet.heads, head = at + 1 < heads.length ? heads[at + 1].name : '';
  return (head: head == '' ? name : '$name, $head', rows: factsOf(cell.said ?? const [], sheetWritten(sheet)));
}

/// What stands behind an amount, and the colour of the words on it.
Filled Function(SheetCell cell) paintsOf(Sheet sheet, Paper paper) {
  final amounts = sheet.amounts;
  if (amounts == null) return (cell) => paper.amountOf('main', cell.strength);
  final all = [for (final row in sheet.rows) for (final cell in row.cells) if (cell.is_ == 'amount') cell.number];
  final from = amounts.from ?? least([0, ...all]), to = amounts.to ?? (all.isEmpty ? 0.0 : most(all));
  return (cell) => paper.amountIn(from, to, amounts, cell.number);
}

/// With other names, another order and another way to write. What is not there ends in `missed`.
({Sheet sheet, bool isLess}) styledSheet(Sheet sheet, ChartLook look, Set<String> missed) {
  final heads = sheet.heads, rows = sheet.rows, names = look.names, order = look.order;
  final known = {for (final one in heads) one.name, for (final one in rows) one.name};
  missed.addAll([...order, ...names.keys].where((name) => !known.contains(name)));

  /// The old places in their new order. All of them, if none is meant. Those outside stay at their ends.
  List<int> places(List<String> all, int first, int last) {
    final meant = [for (final name in order.toSet()) if (all.indexOf(name) case final at when at >= first && at < last) at];
    return [
      for (var i = 0; i < first; i++) i, if (meant.isEmpty) for (var i = first; i < last; i++) i else ...meant, for (var i = last; i < all.length; i++) i,
    ];
  }

  final down = places([for (final one in rows) one.name], 0, rows.lastOrNull?.kind == 'all' ? rows.length - 1 : rows.length);
  final right = places([for (final one in heads) one.name], 1, heads.lastOrNull?.isAll ?? false ? heads.length - 1 : heads.length);
  return (
    isLess: down.length < rows.length || right.length < heads.length,
    sheet: Sheet({
      ...sheet.json, 'format': ?look.format, 'amounts': ?look.json['amounts'],
      'heads': [for (final at in right) {...heads[at].json, 'name': names[heads[at].name] ?? heads[at].name}],
      'rows': [
        for (final at in down)
          if ((rows[at], rows[at].cells) case (final row, final cells)) {...row.json, 'name': names[row.name] ?? row.name, 'cells': [for (final at in right.skip(1)) cells[at - 1].json]},
      ],
    }),
  );
}
