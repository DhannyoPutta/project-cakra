// A table that is a result: its search, its filters, its order and its rows. More of them come
// before one has scrolled to the end.

import 'package:flutter/gestures.dart';
import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';

import '../core/here.dart';
import '../core/server.dart';
import '../giving/of_step.dart';
import '../hold.dart';
import '../look/theme.dart';
import '../look/wear.dart';
import '../parts/button.dart';
import '../parts/hint.dart';
import '../parts/press.dart';
import '../parts/scrolled.dart';
import '../state.dart';
import 'seen.dart';
import 'sheet.dart';
import 'sift.dart';
import 'sifter.dart';
import 'sifting.dart';

class ResultTable extends StatefulWidget {
  const ResultTable({super.key, required this.step, required this.result, this.onSifter});
  final Seen step;
  final String result;

  /// Gives the order and the filters to whoever shows something about the table beside it, and
  /// nothing when they are gone.
  final ValueChanged<Sifter?>? onSifter;

  @override
  State<ResultTable> createState() => _ResultTableState();
}

class _ResultTableState extends State<ResultTable> {
  Server? _server;
  Sifter? _sifter;

  /// The column that somebody wants to filter.
  String? _open;
  final _signs = <String, FocusNode>{};

  @override
  void didChangeDependencies() {
    super.didChangeDependencies();
    final server = Here.of(context);
    if (server.at == _server?.at && server.past == _server?.past) return;
    _server = server;
    _begin();
  }

  void _begin() {
    _sifter?.dispose();
    _open = null;
    _sifter = Sifter(_server!, widget.step, widget.result)..addListener(_onNews);
    widget.onSifter?.call(_sifter);
  }

  @override
  void didUpdateWidget(ResultTable old) {
    super.didUpdateWidget(old);
    old.step.name == widget.step.name && old.result == widget.result ? _sifter!.step = widget.step : _begin();
  }

  @override
  void dispose() {
    widget.onSifter?.call(null);
    _sifter?.dispose();
    for (final node in _signs.values) {
      node.dispose();
    }
    super.dispose();
  }

  void _onNews() => setState(() {
    // It could lie above the question.
    if (_sifter!.before != null) _open = null;
  });

  void _openFilter(String? column) {
    if (mounted) setState(() => _open = column);
  }

  @override
  Widget build(BuildContext context) {
    final sifter = _sifter!, sift = sifter.sift, table = sifter.table, title = tableTitle(widget.step, widget.result);
    final before = sifter.before, problem = sifter.problem;
    // Nothing is there yet, or never, such as after a column went away that it was sorted by.
    void plain() => sifter.change(const Sift());
    final said = before == null && problem == null ? null : Column(mainAxisSize: MainAxisSize.min, children: [
      if (before != null) AskFirst(before: before, name: title.name, onLeave: table == null ? plain : sifter.stop),
      if (problem != null) SiftTrouble(problem: problem, sifter: sifter),
    ]);
    if (table == null) return Padding(padding: EdgeInsets.only(top: said == null ? 0 : Gaps.m), child: said);
    final columns = table.columns, open = columns.where((one) => one.name == _open).firstOrNull;
    // Nobody sorts one row.
    final canSift = !sift.isNothing || table.rows.length > 1;
    return Stack(children: [
      TableGrid(
        table, isBand: true, bar: SiftBar(title: title, canSift: canSift, sifter: sifter, table: table, give: giveTable(_server!, widget.step, widget.result, sifter)), below: said,
        after: table.rows.isEmpty ? (sift.isPart ? 'No row fits.' : 'No rows.') : null, onEnd: table.hasMore && problem == null ? sifter.more : null,
        head: !canSift ? null : (column) => _Head(
          column: column.name, type: _typeOf(column), sort: sift.sort, isFiltered: sift.filters.any((one) => one.column == column.name), isOpen: _open == column.name,
          sign: _signs[column.name] ??= FocusNode(), onSort: () => sifter.change(sift.sortedBy(nextSort(sift.sort, column.name))),
          onFilter: () => _openFilter(_open == column.name ? null : column.name),
        ),
      ),
      if (open != null) FilterOf(
        key: ValueKey(open.name), column: open, near: dayNear(table, open.name), opener: _signs[open.name]!, sifter: sifter, step: widget.step.name,
        result: widget.result,
        version: widget.step.version, onClose: () => _openFilter(null),
        onAsk: (asks) => sifter.askFirst(asks, filtering(open.name), () => _openFilter(open.name)),
      ),
    ]);
  }
}

/// The rows of a table and the names of its columns, without anything to do. It is as high as all of
/// them, and scrolls with what it stands in.
class TableGrid extends StatefulWidget {
  const TableGrid(this.table, {super.key, this.isBand = false, this.bar, this.below, this.after, this.head, this.onEnd});
  final Rows table;

  /// From edge to edge, with these above the names. Both stay in sight.
  final bool isBand;
  final Widget? bar, below;

  /// A sentence below the rows.
  final String? after;

  /// The first line of a column, if one can do something with it.
  final Widget Function(TableColumn column)? head;
  final VoidCallback? onEnd;

  @override
  State<TableGrid> createState() => _TableGridState();
}

class _TableGridState extends State<TableGrid> {
  final _sheet = GlobalKey(), _hold = Hold(), _marked = ValueNotifier<Marked?>(null);
  late SheetWords _words = SheetWords.of(widget.table);
  ScrolledState? _scrolled;
  int _times = 0;
  late final String? Function() _copy = _markedWords;

  @override
  void didUpdateWidget(TableGrid old) {
    super.didUpdateWidget(old);
    if (identical(old.table.json, widget.table.json)) return;
    _times += 1;
    final before = _words;
    _words = SheetWords.of(widget.table, before);
    // The same place has other values now.
    if (_words != before) _mark(null);
  }

  @override
  void dispose() {
    if (_scrolled?.marked == _copy) _scrolled!.marked = null;
    _hold.dispose();
    _marked.dispose();
    super.dispose();
  }

  String? _markedWords() => _marked.value == null ? null : wordsIn(_words.rows, _marked.value!);

  void _mark(Marked? next) {
    _marked.value = next;
    if (next != null) _scrolled?.marked = _copy;
  }

  void _take(PointerDownEvent event) {
    if (event.kind != PointerDeviceKind.mouse || event.buttons != kPrimaryButton) return;
    final sheet = _sheet.currentContext!.findRenderObject()! as RenderSheet, from = sheet.cellAt(event.position), old = _marked.value;
    if (from == null) return;
    // Nothing around it marks its own words meanwhile.
    GestureBinding.instance.gestureArena.add(event.pointer, _Alone()).resolve(GestureDisposition.accepted);
    _scrolled?.focus();
    void to(({int row, int column}) start, Offset at) {
      final end = sheet.cellAt(at)!;
      _mark((row: start.row, column: start.column, toRow: end.row, toColumn: end.column));
    }

    if (HardwareKeyboard.instance.isShiftPressed && old != null) return to((row: old.row, column: old.column), event.position);
    _mark(null);
    var isFar = false;
    _hold.begin(event, move: (move) {
      isFar = isFar || (move.position - event.position).distance >= unsteady;
      if (isFar) to(from, move.position);
    });
  }

  @override
  Widget build(BuildContext context) {
    _scrolled = Scrolled.maybeOf(context);
    final side = Sideways.positionOf(context);
    // It stands alone somewhere, and scrolls to the side by itself.
    if (side == null) return Sideways(child: Builder(builder: (context) => _sheetOf(context, Sideways.positionOf(context))));
    return _sheetOf(context, side);
  }

  Widget _sheetOf(BuildContext context, ScrollPosition? side) {
    final TableGrid(:table, :isBand, :bar, :below, :after, :head, :onEnd) = widget;
    final look = Look.of(context), scaler = MediaQuery.textScalerOf(context), shape = SheetShape(isBand: isBand, canSift: head != null),
        columns = _words.columns;
    final more = table.moreColumns;
    EdgeInsets around(double above, double under) => EdgeInsets.fromLTRB(isBand ? Gaps.l : 0, above, isBand ? Gaps.l : 0, under);
    return Sheet(
      key: _sheet, words: _words, length: _words.rows.length, shape: shape, widths: _words.widths(shape, look, scaler), look: look, scaler: scaler,
      down: Scrollable.maybeOf(context, axis: Axis.vertical)?.position, side: side, onEnd: onEnd, times: _times, onTake: _take, marked: _marked, bar: bar,
      below: below,
      before: more == 0 ? null : Padding(padding: around(isBand ? Gaps.s : 0, 0), child: Note('${count(more, 'more column')} not shown.')),
      after: after == null ? null : Padding(padding: around(isBand ? Gaps.s : 0, 0), child: Note(after)),
      heads: [
        for (final (i, column) in columns.indexed)
          _HeadOf(column: column, kind: _words.kinds[i], shape: shape, child: head?.call(column)),
      ],
    );
  }
}

/// Wins at once, so that nobody else hears of the pointer.
class _Alone extends GestureArenaMember {
  @override
  void acceptGesture(int pointer) {}

  @override
  void rejectGesture(int pointer) {}
}

/// The type of a column as the engine writes it, such as `DECIMAL(10,2)`. That of a structure can be as long as a page.
String _typeOf(TableColumn column) => column.type.length > 300 ? '${column.type.characters.take(299)}…' : column.type;

/// The name of a column, and in plain words what its values are. The exact type is under the pointer.
class _HeadOf extends StatelessWidget {
  const _HeadOf({required this.column, required this.kind, required this.shape, required this.child});
  final TableColumn column;
  final ({String word, bool isNumber}) kind;
  final SheetShape shape;
  final Widget? child;

  @override
  Widget build(BuildContext context) {
    final look = Look.of(context), side = kind.isNumber ? CrossAxisAlignment.end : CrossAxisAlignment.start;
    final beside = shape.right(isNumber: false), below = shape.right(isNumber: kind.isNumber) - beside;
    return Padding(
      padding: EdgeInsets.fromLTRB(shape.left, shape.isBand ? Gaps.xs + Shapes.line : 0, beside, 0),
      child: Column(crossAxisAlignment: side, mainAxisSize: MainAxisSize.min, children: [
        child ?? Hint(words: _typeOf(column), child: Text(column.name, maxLines: 1, softWrap: false, style: shape.name(look))),
        Padding(padding: EdgeInsets.only(right: below), child: Hint(words: _typeOf(column), child: Text(kind.word, maxLines: 1, softWrap: false, style: shape.kind(look)))),
      ]),
    );
  }
}

/// The name sorts, and the sign beside it filters.
class _Head extends StatelessWidget {
  const _Head({
    required this.column, required this.type, required this.sort, required this.isFiltered, required this.isOpen, required this.sign, required this.onSort, required this.onFilter,
  });
  final String column, type;
  final Sort? sort;
  final bool isFiltered, isOpen;
  final FocusNode sign;
  final VoidCallback onSort, onFilter;

  @override
  Widget build(BuildContext context) {
    final look = Look.of(context), isSorted = sort?.column == column, isDown = sort?.isDown ?? false;
    return Row(mainAxisSize: MainAxisSize.min, children: [
      Press(
        about: 'Sort by $column', hint: 'Sort by $column\n$type', value: isSorted ? (isDown ? 'largest first' : 'smallest first') : null, round: Shapes.roundWell,
        onPress: onSort,
        builder: (context, now) => Container(
          height: Heights.low, decoration: BoxDecoration(color: now.isOver ? look.colours.hover : null, borderRadius: BorderRadius.circular(Shapes.roundWell)),
          child: Row(mainAxisSize: MainAxisSize.min, children: [
            Text(column, maxLines: 1, softWrap: false, style: look.words(size: Fonts.name, line: Heights.low, weight: Fonts.strong)),
            SizedBox(width: Gaps.l, child: isSorted
                ? Text(isDown ? '↓' : '↑', textAlign: TextAlign.center,
                    style: look.words(size: Fonts.name, line: Heights.low, weight: Fonts.strong, colour: look.colours.medium)) : null),
          ]),
        ),
      ),
      SignButton(words: 'Filter $column', sign: Signs.filter, isLow: true, isOn: isFiltered ? true : null, isOpen: isOpen, focus: sign, onPress: onFilter),
    ]);
  }
}
