// The rows of a table with the names of its columns above them. It draws only what shows, and what
// stands above the rows stays in sight while they scroll. It scrolls with what it stands in.

import 'dart:math';

import 'package:flutter/rendering.dart';
import 'package:flutter/widgets.dart';

import '../compare/different.dart' show Cells;
import '../look/colours.dart';
import '../look/theme.dart';
import '../look/wear.dart';
import '../parts/scrolled.dart';
import 'kinds.dart';
import 'sift.dart';

/// How a table stands. In a `band`, it goes from edge to edge with a line below each row. Its names
/// have a sign beside them with `canSift`. Without a band it is only as wide as it has to be.
@immutable
class SheetShape {
  const SheetShape({required this.isBand, this.canSift = false});
  final bool isBand, canSift;

  static const row = 27.0, _sign = Gaps.l + Heights.low;
  double get head => isBand ? canSift ? 50 : 46 : 40;
  double get left => isBand ? Gaps.l : 0;

  /// What is free at the right. Numbers stand below their name, and not below the sign.
  double right({required bool isNumber}) => isBand ? Gaps.l + (canSift && isNumber ? _sign : 0) : Gaps.xxl;

  /// What a name needs besides its letters.
  double get besideName => left + (isBand ? Gaps.l + (canSift ? _sign : 0) : Gaps.xxl);

  /// No column is wider, however long its values are.
  static const most = 420.0;

  TextStyle name(Look look) => look.words(size: isBand ? Fonts.name : Fonts.point, line: canSift ? Heights.low : null, weight: Fonts.strong);
  TextStyle kind(Look look) => look.words(size: Fonts.tag, line: isBand ? 16 : null, colour: look.colours.soft);
  TextStyle cell(Look look) => look.words(size: Fonts.point, line: 18).copyWith(fontFeatures: const [FontFeature.tabularFigures()]);

  @override
  bool operator ==(Object other) => other is SheetShape && other.isBand == isBand && other.canSift == canSift;

  @override
  int get hashCode => Object.hash(isBand, canSift);
}

/// The words of a table. Rows that come later go below, and those that are known are not read again.
class SheetWords {
  SheetWords._(this.columns) : kinds = [for (final one in columns) kindOf(one.type)],
      _words = [for (final one in columns) cellWordsOf(name: one.name, type: one.type)];

  /// With what `before` knows, if this is the same table with more rows.
  factory SheetWords.of(Rows table, [SheetWords? before]) {
    final columns = table.columns, rows = table.rows;
    final isMore = before != null && before.rows.isNotEmpty && rows.length > before.rows.length &&
        '${before.columns}' == '$columns' && identical(before.rows.last, rows[before.rows.length - 1]);
    final words = isMore ? before : SheetWords._(columns);
    return words..rows = rows;
  }

  final List<TableColumn> columns;
  final List<({String word, bool isNumber})> kinds;
  final List<String Function(String)> _words;
  List<Cells> rows = const [];

  static final _space = RegExp(r'[ \t\n\r\f]+');

  /// Nothing for a value that is not there.
  String? at(int row, int column) {
    final value = rows[row][column];
    return value == null ? null : _words[column](value).replaceAll(_space, ' ');
  }

  final _wides = <(SheetShape, TextScaler), ({int read, List<double> wides})>{};

  /// How wide each column is: as its longest words.
  List<double> widths(SheetShape shape, Look look, TextScaler scaler) {
    final known = _wides[(shape, scaler)], ruler = _Ruler.of(shape.cell(look), scaler);
    final wides = known?.wides.toList() ?? [
      for (final (i, one) in columns.indexed)
        max(
          _wideOf(one.name, shape.name(look), scaler) + shape.besideName,
          _wideOf(kinds[i].word, shape.kind(look), scaler) + shape.left + shape.right(isNumber: kinds[i].isNumber),
        ),
    ];
    if (known?.read == rows.length) return wides;
    for (var column = 0; column < columns.length; column++) {
      final beside = shape.left + shape.right(isNumber: kinds[column].isNumber);
      // Only what could be the longest is really measured.
      final long = <({String words, double wide})>[];
      for (var row = known?.read ?? 0; row < rows.length; row++) {
        final words = at(row, column) ?? _empty, wide = ruler.about(words);
        if (wide + beside < wides[column] * 0.9 || (long.length == 3 && wide <= long.last.wide)) continue;
        long..add((words: words, wide: wide))..sort((a, b) => b.wide.compareTo(a.wide));
        if (long.length > 3) long.removeLast();
      }
      for (final (:words, wide: _) in long) {
        wides[column] = max(wides[column], min(SheetShape.most, _wideOf(words, ruler.style, scaler) + beside));
      }
    }
    _wides[(shape, scaler)] = (read: rows.length, wides: wides);
    return wides;
  }
}

const _empty = 'empty';

TextPainter _painter(String words, TextStyle style, TextScaler scaler, double most) =>
    TextPainter(text: TextSpan(text: words, style: style), textDirection: TextDirection.ltr, textScaler: scaler, maxLines: 1,
        ellipsis: '…')..layout(maxWidth: max(0, most));

/// On whole pixels, so that nothing is cut for a part of one.
double _wideOf(String words, TextStyle style, TextScaler scaler) {
  final painter = _painter(words, style, scaler, double.infinity), wide = painter.width.ceilToDouble();
  painter.dispose();
  return wide;
}

/// Knows about how wide words are, from how wide each of their letters is alone.
class _Ruler {
  _Ruler._(this.style, this._scaler);
  final TextStyle style;
  final TextScaler _scaler;
  final _wides = <int, double>{};

  static final _all = <(String?, double?, TextScaler), _Ruler>{};
  static _Ruler of(TextStyle style, TextScaler scaler) => _all[(style.fontFamily, style.fontSize, scaler)] ??= _Ruler._(style, scaler);

  double about(String words) {
    var all = 0.0;
    for (final letter in words.runes) {
      all += _wides[letter] ??= _wideAlone(letter);
      if (all > SheetShape.most) break;
    }
    return all;
  }

  double _wideAlone(int letter) {
    // A space at the end has no width.
    final painter = _painter('${String.fromCharCode(letter)}|', style, _scaler, double.infinity), bar = _painter('|', style, _scaler, double.infinity);
    final wide = painter.width - bar.width;
    painter.dispose();
    bar.dispose();
    return wide;
  }
}

/// Some cells, from one corner to the other.
typedef Marked = ({int row, int column, int toRow, int toColumn});

class Sheet extends MultiChildRenderObjectWidget {
  Sheet({
    super.key, required this.words, required this.length, required this.shape, required this.widths, required this.look, required this.scaler,
    required List<Widget> heads,
    this.times = 0,
    Widget? bar, Widget? below, Widget? before, Widget? after, this.down, this.side, this.onEnd, this.onTake, this.marked,
  }) : super(children: [bar ?? _nothing, below ?? _nothing, before ?? _nothing, after ?? _nothing, ...heads]);

  static const _nothing = SizedBox.shrink();

  final SheetWords words;

  /// How many rows there are. `words` stays the same when more of them come.
  final int length;
  final SheetShape shape;
  final List<double> widths;
  final Look look;
  final TextScaler scaler;

  /// What it scrolls with, down and to the side.
  final ScrollPosition? down, side;

  /// Somebody comes near to the end, once for each of `times`: whoever has other rows counts it up.
  final VoidCallback? onEnd;
  final int times;

  /// The pointer goes down on the rows.
  final PointerDownEventListener? onTake;
  final ValueNotifier<Marked?>? marked;

  @override
  RenderSheet createRenderObject(BuildContext context) => RenderSheet(this);

  @override
  void updateRenderObject(BuildContext context, RenderSheet renderObject) => renderObject.of = this;
}

class _Place extends ContainerBoxParentData<RenderBox> {}

/// So near to its end, the next rows are fetched.
const _early = 300.0;

class RenderSheet extends RenderBox with ContainerRenderObjectMixin<RenderBox, _Place>, RenderBoxContainerDefaultsMixin<RenderBox, _Place> {
  RenderSheet(this._of);

  Sheet _of;
  RenderSideways? _side;
  final _drawn = <int, List<TextPainter?>>{};
  bool _isTelling = false, _isNear = false;

  set of(Sheet next) {
    final old = _of;
    _of = next;
    if (attached) {
      _listen(old, isOn: false);
      _listen(next, isOn: true);
    }
    if (old.words != next.words || old.look != next.look || old.scaler != next.scaler || old.shape != next.shape) {
      _forget();
      markNeedsLayout();
    }
    if (!_isSame(old.widths, next.widths)) {
      _forget();
      markNeedsLayout();
    }
    if (old.length != next.length) markNeedsLayout();
    if (old.times != next.times || old.onEnd == null) _isNear = false;
    markNeedsPaint();
  }

  static bool _isSame(List<double> one, List<double> other) {
    if (one.length != other.length) return false;
    for (var i = 0; i < one.length; i++) {
      if (one[i] != other[i]) return false;
    }
    return true;
  }

  void _forget() {
    for (final row in _drawn.values) {
      for (final one in row) {
        one?.dispose();
      }
    }
    _drawn.clear();
  }

  void _listen(Sheet to, {required bool isOn}) {
    for (final Listenable? one in [to.down, to.side, to.marked]) {
      isOn ? one?.addListener(_onMove) : one?.removeListener(_onMove);
    }
  }

  void _onMove() {
    markNeedsPaint();
    markNeedsSemanticsUpdate();
  }

  @override
  void attach(PipelineOwner owner) {
    super.attach(owner);
    _listen(_of, isOn: true);
    for (RenderObject? one = parent; one != null; one = one.parent) {
      if (one is RenderSideways) {
        _side = one;
        break;
      }
    }
  }

  @override
  void detach() {
    _listen(_of, isOn: false);
    _side?.wide(this, null);
    _side = null;
    super.detach();
  }

  @override
  void dispose() {
    _forget();
    super.dispose();
  }

  @override
  void setupParentData(RenderBox child) {
    if (child.parentData is! _Place) child.parentData = _Place();
  }

  late double _barHigh, _belowHigh, _beforeHigh;
  RenderBox get _bar => firstChild!;
  RenderBox get _below => childAfter(_bar)!;
  RenderBox get _before => childAfter(_below)!;
  RenderBox get _after => childAfter(_before)!;

  double get _wide => _of.widths.fold(0, (all, one) => all + one);

  /// Where the names are while nothing is scrolled, and the first row.
  double get _headTop => _barHigh + _belowHigh + _beforeHigh;
  double get _rowsTop => _headTop + _of.shape.head;
  double get _rowsEnd => _rowsTop + _of.length * SheetShape.row;

  @override
  void performLayout() {
    final room = constraints.maxWidth, tight = BoxConstraints.tightFor(width: room);
    double high(RenderBox child, BoxConstraints limits) => (child..layout(limits, parentUsesSize: true)).size.height;
    _barHigh = high(_bar, tight);
    _belowHigh = high(_below, tight);
    _beforeHigh = high(_before, tight);
    final after = high(_after, tight);
    var head = childAfter(_after);
    for (final wide in _of.widths) {
      head!.layout(BoxConstraints.tightFor(width: wide, height: _of.shape.head));
      head = childAfter(head);
    }
    size = constraints.constrain(Size(room, _rowsEnd + after));
    final side = _side;
    // What is beside it, such as the edge of the panel, is still there at the end.
    if (side != null) side.wide(this, _wide + side.constraints.maxWidth - room);
  }

  @override
  double computeMinIntrinsicWidth(double height) => 0;
  @override
  double computeMaxIntrinsicWidth(double height) => _wide;
  @override
  double computeMinIntrinsicHeight(double width) => _of.shape.head + _of.length * SheetShape.row;
  @override
  double computeMaxIntrinsicHeight(double width) => computeMinIntrinsicHeight(width);

  /// What shows of it, from the top on, and how far it is moved to the left.
  ({double top, double bottom, double left}) get _seen {
    final side = _of.side, left = side != null && side.hasPixels ? side.pixels : 0.0, view = _of.down == null ? null : RenderAbstractViewport.maybeOf(this);
    if (view == null) return (top: 0, bottom: size.height, left: left);
    final top = -MatrixUtils.transformPoint(getTransformTo(view), Offset.zero).dy;
    return (top: top, bottom: top + (view as RenderBox).size.height, left: left);
  }

  double _headAt(double top) => max(_headTop, min(top + _barHigh, _rowsEnd - _of.shape.head));

  /// Where a child is now. The first two do not go to the side.
  Iterable<(RenderBox, Offset)> get _places sync* {
    final (:top, :left, bottom: _) = _seen;
    yield (_bar, Offset(0, max(0, min(top, size.height - _barHigh))));
    yield (_below, Offset(0, max(_barHigh, min(top + _barHigh, size.height - _belowHigh))));
    final headTop = _headAt(top);
    var x = -left, i = 0;
    for (var head = childAfter(_after); head != null; head = childAfter(head)) {
      yield (head, Offset(x, headTop));
      x += _of.widths[i++];
    }
    yield (_before, Offset(-left, _barHigh + _belowHigh));
    yield (_after, Offset(-left, _rowsEnd));
  }

  @override
  void applyPaintTransform(RenderBox child, Matrix4 transform) {
    final at = _places.firstWhere((one) => one.$1 == child).$2;
    transform.translateByDouble(at.dx, at.dy, 0, 1);
  }

  @override
  bool hitTestChildren(BoxHitTestResult result, {required Offset position}) {
    for (final (child, at) in _places) {
      if (!(at & child.size).contains(position)) continue;
      result.addWithPaintOffset(offset: at, position: position, hitTest: (result, inside) => child.hitTest(result, position: inside));
      // Whatever it lies on is not hit.
      return true;
    }
    return false;
  }

  @override
  bool hitTestSelf(Offset position) => true;

  @override
  void handleEvent(PointerEvent event, BoxHitTestEntry entry) {
    if (event is! PointerDownEvent || _of.onTake == null) return;
    final at = entry.localPosition;
    if (at.dy < _headAt(_seen.top) + _of.shape.head || at.dy >= _rowsEnd || _places.take(2).any((one) => (one.$2 & one.$1.size).contains(at))) return;
    _of.onTake!(event);
  }

  /// The cell there in the window, or the next one.
  ({int row, int column})? cellAt(Offset global) {
    final at = globalToLocal(global), last = _of.length - 1;
    if (last < 0 || _of.widths.isEmpty) return null;
    var end = -_seen.left, column = -1;
    do {
      column += 1;
      end += _of.widths[column];
    } while (at.dx >= end && column < _of.widths.length - 1);
    return (row: ((at.dy - _rowsTop) / SheetShape.row).floor().clamp(0, last), column: column);
  }

  @override
  void paint(PaintingContext context, Offset offset) {
    final Sheet(:shape, :look, :length) = _of;
    final seen = _seen, colours = look.colours, headTop = _headAt(seen.top), headEnd = headTop + shape.head;
    final first = max(0, ((max(seen.top, headEnd) - _rowsTop) / SheetShape.row).floor()),
        last = min(length, ((seen.bottom - _rowsTop) / SheetShape.row).ceil());
    if (last > first) {
      final canvas = context.canvas
        ..save()
        ..clipRect(Rect.fromLTRB(shape.isBand ? 0 : -Gaps.l, headEnd, size.width + (shape.isBand ? 0 : Gaps.l), max(headEnd, seen.bottom)).shift(offset));
      _paintRows(canvas, offset, seen.left, first, last, colours);
      canvas.restore();
    }
    _paintHead(context.canvas, offset, seen.left, headTop, colours);
    // In turn, so that the bar lies above the rest. What is too far to the side is left out.
    for (final (child, at) in _places.toList().reversed) {
      if (at.dx > size.width + Gaps.l || at.dx + child.size.width < -Gaps.l || child.size.isEmpty) continue;
      context.paintChild(child, offset + at);
    }
    final isNear = size.height - seen.bottom < _early;
    if (isNear && !_isNear) _tellEnd();
    _isNear = isNear;
    if (_drawn.length > 4 * (last - first) + 50) {
      _drawn.removeWhere((row, all) {
        final isGone = row < first - 20 || row > last + 20;
        if (isGone) for (final one in all) one?.dispose();
        return isGone;
      });
    }
  }

  void _tellEnd() {
    if (_isTelling) return;
    _isTelling = true;
    WidgetsBinding.instance.addPostFrameCallback((_) {
      _isTelling = false;
      if (attached) _of.onEnd?.call();
    });
  }

  void _paintHead(Canvas canvas, Offset offset, double left, double top, Colours colours) {
    final shape = _of.shape;
    if (!shape.isBand) {
      final wide = min(_wide - left, size.width + Gaps.l);
      return canvas.drawRect(Rect.fromLTRB(-Gaps.l, top, wide, top + shape.head).shift(offset), Paint()..color = colours.panel);
    }
    final band = Rect.fromLTWH(0, top, size.width, shape.head).shift(offset), line = Paint()..color = colours.edge;
    canvas
      ..drawRect(band, Paint()..color = colours.card)
      ..drawRect(Rect.fromLTWH(band.left, band.top, band.width, Shapes.line), line)
      ..drawRect(Rect.fromLTWH(band.left, band.bottom - Shapes.line, band.width, Shapes.line), line);
  }

  void _paintRows(Canvas canvas, Offset offset, double left, int first, int last, Colours colours) {
    final Sheet(:shape, :widths, :words, :marked) = _of;
    final all = <(int, double)>[];
    var x = -left;
    for (final (i, wide) in widths.indexed) {
      if (x + wide > -Gaps.l && x < size.width + Gaps.l) all.add((i, x));
      x += wide;
    }
    double topOf(int row) => (offset.dy + _rowsTop + row * SheetShape.row).roundToDouble();
    if (marked?.value case final mark?) {
      final (:left, :top, :right, :bottom) = _cornersOf(mark);
      final from = all.where((one) => one.$1 >= left).firstOrNull, to = all.where((one) => one.$1 <= right).lastOrNull;
      if (from != null && to != null && from.$1 <= to.$1) {
        final box = Rect.fromLTRB(offset.dx + from.$2, topOf(top), offset.dx + to.$2 + widths[to.$1], topOf(bottom + 1));
        canvas.drawRect(box, Paint()..color = colours.picked);
      }
    }
    final line = Paint()..color = shape.isBand ? colours.rowEdge : colours.edge, end = shape.isBand ? size.width : x;
    for (var row = first; row < last; row++) {
      final top = topOf(row), drawn = _drawn[row] ??= List.filled(widths.length, null);
      final lineTop = shape.isBand ? top + SheetShape.row - Shapes.line : top;
      canvas.drawRect(Rect.fromLTRB(offset.dx + (shape.isBand ? 0 : -left), lineTop, offset.dx + end, lineTop + Shapes.line), line);
      for (final (column, x) in all) {
        final isNumber = words.kinds[column].isNumber, right = shape.right(isNumber: isNumber);
        final painter = drawn[column] ??= _draw(row, column, widths[column] - shape.left - right);
        final at = isNumber ? x + widths[column] - right - painter.width : x + shape.left;
        painter.paint(canvas, Offset(offset.dx + at, top + (shape.isBand ? Gaps.xs : Gaps.xs + Shapes.line)));
      }
    }
  }

  TextPainter _draw(int row, int column, double most) {
    final words = _of.words.at(row, column), style = _of.shape.cell(_of.look);
    return _painter(words ?? _empty, words == null ? style.copyWith(color: _of.look.colours.soft) : style, _of.scaler, most);
  }

  final _nodes = <SemanticsNode>[];

  @override
  void describeSemanticsConfiguration(SemanticsConfiguration config) {
    super.describeSemanticsConfiguration(config);
    config
      ..isSemanticBoundary = true
      ..explicitChildNodes = true;
  }

  /// One for each row that shows, with the names of the columns.
  @override
  void assembleSemanticsNode(SemanticsNode node, SemanticsConfiguration config, Iterable<SemanticsNode> children) {
    final (:top, :bottom, left: _) = _seen;
    final words = _of.words, first = max(0, ((top - _rowsTop) / SheetShape.row).floor()), last = min(_of.length, ((bottom - _rowsTop) / SheetShape.row).ceil());
    final many = max(0, last - first);
    while (_nodes.length < many) {
      _nodes.add(SemanticsNode(showOnScreen: showOnScreen));
    }
    _nodes.length = many;
    for (var i = 0; i < many; i++) {
      final row = first + i;
      _nodes[i]
        ..rect = Rect.fromLTWH(0, _rowsTop + row * SheetShape.row, size.width, SheetShape.row)
        ..updateWith(config: SemanticsConfiguration()
          ..textDirection = TextDirection.ltr
          ..label = [for (final (column, one) in words.columns.indexed) '${one.name}: ${words.at(row, column) ?? _empty}'].join(', '));
    }
    node.updateWith(config: config, childrenInInversePaintOrder: [...children, ..._nodes]);
  }

  @override
  void clearSemantics() {
    super.clearSemantics();
    _nodes.clear();
  }
}

({int left, int top, int right, int bottom}) _cornersOf(Marked mark) => (
  left: min(mark.column, mark.toColumn), top: min(mark.row, mark.toRow), right: max(mark.column, mark.toColumn), bottom: max(mark.row, mark.toRow),
);

/// The values of those cells, as every program for tables reads them.
String wordsIn(List<Cells> rows, Marked mark) {
  final (:left, :top, :right, :bottom) = _cornersOf(mark);
  return [
    for (final row in rows.skip(top).take(bottom - top + 1))
      [for (var column = left; column <= right; column++) (row[column] ?? '').replaceAll(RegExp(r'[\t\r\n]+'), ' ')].join('\t'),
  ].join('\n');
}
