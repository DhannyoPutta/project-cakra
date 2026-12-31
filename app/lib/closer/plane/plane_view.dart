// The plane itself: its colours, the numbers in the cells from near, and the rows and columns at the
// edges. It is painted from one picture with a point for each place.

import 'dart:math';
import 'dart:ui' as ui;

import 'package:flutter/foundation.dart';
import 'package:flutter/gestures.dart';
import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';

import '../../hold.dart';
import '../../look/colours.dart';
import '../../look/theme.dart';
import '../../look/wear.dart';
import '../../parts/button.dart' show Working;
import '../../parts/chart/words.dart' show numberWords;
import '../../parts/press.dart' show RingPainter;
import '../../parts/scrolled.dart' show Note;
import '../../state.dart' show inGroups, large, sentence;
import '../span.dart' show stepFor;
import 'cells.dart';
import 'plane_lens.dart';

/// Diagonal lines, for what has no colour: no number, or not in the file any more.
void hatch(Canvas canvas, Rect box, Color back, Color line, {double apart = 5}) {
  if (box.isEmpty) return;
  canvas
    ..save()
    ..clipRect(box)
    ..drawRect(box, Paint()..color = back);
  final path = Path();
  for (var x = (box.left - box.height) ~/ apart * apart; x < box.right; x += apart) {
    path
      ..moveTo(x, box.bottom)
      ..lineTo(x + box.height, box.top);
  }
  canvas
    ..drawPath(path, Paint()
      ..color = line
      ..style = PaintingStyle.stroke
      ..strokeWidth = 1.5)
    ..restore();
}

void oddHatch(Canvas canvas, Rect box, Colours colours) => hatch(canvas, box, colours.panel, colours.note);
void goneHatch(Canvas canvas, Rect box, Colours colours) => hatch(canvas, box, colours.panel, colours.edge, apart: 8);

class PlaneView extends StatefulWidget {
  const PlaneView(this.lens, {super.key});
  final PlaneLens lens;

  @override
  State<PlaneView> createState() => _PlaneViewState();
}

class _PlaneViewState extends State<PlaneView> {
  final _hold = Hold(), _focus = FocusNode(), _over = ValueNotifier<Cell?>(null), _letters = _Letters();
  bool _isRinged = false;
  double _scale = 1;

  PlaneLens get _lens => widget.lens;

  @override
  void dispose() {
    _hold.dispose();
    _focus.dispose();
    _over.dispose();
    _letters.clear();
    super.dispose();
  }

  void _onDown(PointerDownEvent event) {
    _focus.requestFocus();
    var last = event.position, isMoved = false;
    final sight = _lens.sight;
    _hold.begin(event, move: (move) {
      if (!isMoved && (move.position - event.position).distance < unsteady) return;
      isMoved = true;
      sight.move(move.position - last);
      last = move.position;
    }, drop: () {
      if (isMoved) return;
      if (sight.cellUnder(event.localPosition) case final cell?) _lens.pickUnder(cell);
    });
  }

  void _onSignal(PointerSignalEvent event) {
    if (event is PointerScaleEvent) return _lens.sight.zoomAt(event.scale, event.localPosition);
    if (event is! PointerScrollEvent) return;
    GestureBinding.instance.pointerSignalResolver.register(event, (_) => _lens.sight.zoomAt(exp(-event.scrollDelta.dy / 400), event.localPosition));
  }

  KeyEventResult _onKey(FocusNode _, KeyEvent event) {
    final keys = HardwareKeyboard.instance;
    if (event is KeyUpEvent || keys.isControlPressed || keys.isMetaPressed || keys.isAltPressed) return KeyEventResult.ignored;
    final lens = _lens, sight = lens.sight, cell = lens.chosenCell, others = lens.others;
    void go(int across, int down) {
      if (cell == null || !sight.shows(cell.row, cell.column)) return sight.move(Offset(-across * 60, -down * 60));
      final by = keys.isShiftPressed ? 10 : 1;
      final row = (cell.row + (sight.isUpward ? -down : down) * by).clamp(0, sight.rows - 1), column = (cell.column + (sight.isBackward ? -across : across) * by).clamp(0, sight.columns - 1);
      lens.pickCell(row, column);
      sight.bring(row, column);
    }

    switch (event.logicalKey) {
      case LogicalKeyboardKey.arrowLeft: go(-1, 0);
      case LogicalKeyboardKey.arrowRight: go(1, 0);
      case LogicalKeyboardKey.arrowUp: go(0, -1);
      case LogicalKeyboardKey.arrowDown: go(0, 1);
      case LogicalKeyboardKey.home: sight.look(middle: Offset.zero);
      case LogicalKeyboardKey.end: sight.look(middle: Offset(sight.columns.toDouble(), sight.rows.toDouble()));
      case LogicalKeyboardKey.pageUp when others.isNotEmpty: lens.go(others.last, lens.at[others.last] - 1);
      case LogicalKeyboardKey.pageDown when others.isNotEmpty: lens.go(others.last, lens.at[others.last] + 1);
      default: return KeyEventResult.ignored;
    }
    return KeyEventResult.handled;
  }

  String get _said {
    final (:fromRow, :toRow, :fromColumn, :toColumn) = _lens.sight.seen();
    final chosen = _lens.chosenCell;
    return [
      'Rows ${inGroups(fromRow)} to ${inGroups(toRow - 1)}, columns ${inGroups(fromColumn)} to ${inGroups(toColumn - 1)}',
      if (chosen != null) 'Picked: row ${inGroups(chosen.row)}, column ${inGroups(chosen.column)}, ${_lens.chosen!.words ?? 'no number'}',
    ].join('. ');
  }

  @override
  Widget build(BuildContext context) {
    final lens = _lens, look = Look.of(context), sharp = MediaQuery.devicePixelRatioOf(context);
    Widget says(String words) => Padding(padding: const EdgeInsets.all(Gaps.l), child: Note(words));
    if (lens.isEmpty) return says('There are no numbers in it: one of its directions has a length of 0.');
    if (lens.trouble != null && lens.cells == null) return says(sentence(large(lens.trouble!)));
    lens.toneIn(look.colours);
    final edges = lens.isScan ? const EdgeInsets.all(Gaps.m) : const EdgeInsets.fromLTRB(_left, _above, Gaps.m, Gaps.xs);
    return Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
      Expanded(child: LayoutBuilder(builder: (context, box) {
        final room = edges.deflateSize(box.biggest);
        WidgetsBinding.instance.addPostFrameCallback((_) => mounted ? lens.lay(room, sharp) : null);
        return Semantics(
          container: true, image: true, label: 'The numbers as colours', value: _said, hint: 'Plus and minus go closer and further away, the arrow keys move',
          child: Focus(
            focusNode: _focus, autofocus: true, onKeyEvent: _onKey, onFocusChange: (has) => setState(() => _isRinged = has && HardwareKeyboard.instance.logicalKeysPressed.isNotEmpty),
            child: CustomPaint(
              foregroundPainter: _isRinged ? RingPainter(look.colours.main, round: Shapes.roundPanel, away: -Shapes.focus) : null,
              child: Stack(children: [
                Positioned.fill(child: RepaintBoundary(child: CustomPaint(painter: _PlanePainter(lens, look, _letters, edges: edges)))),
                if (lens.cells == null && lens.whole == null && lens.asks == null) Positioned.fill(child: Center(child: Row(mainAxisSize: MainAxisSize.min, spacing: Gaps.s, children: [
                  Working(colour: look.colours.soft), Text('Reading the numbers…', style: look.words(size: Fonts.calm, colour: look.colours.soft)),
                ]))),
                Positioned.fill(left: edges.left, top: edges.top, right: edges.right, bottom: edges.bottom, child: MouseRegion(
                  cursor: SystemMouseCursors.precise, onHover: (event) => _over.value = lens.sight.cellUnder(event.localPosition), onExit: (_) => _over.value = null,
                  child: Listener(
                    behavior: HitTestBehavior.opaque, onPointerDown: _onDown, onPointerSignal: _onSignal, onPointerPanZoomStart: (_) => _scale = 1,
                    onPointerPanZoomUpdate: (event) {
                      lens.sight.move(event.localPanDelta);
                      if (event.scale != _scale) lens.sight.zoomAt(event.scale / _scale, event.localPosition);
                      _scale = event.scale;
                    },
                  ),
                )),
              ]),
            ),
          ),
        );
      })),
      Padding(padding: const EdgeInsets.fromLTRB(Gaps.m, Gaps.xs, Gaps.m, Gaps.s), child: _Foot(lens, _over)),
    ]);
  }

  /// For the numbers of the rows and columns.
  static const _left = 52.0, _above = 22.0;
}

/// Which colour is which number, and what is under the pointer.
class _Foot extends StatelessWidget {
  const _Foot(this.lens, this.over);
  final PlaneLens lens;
  final ValueListenable<Cell?> over;

  @override
  Widget build(BuildContext context) {
    final look = Look.of(context), soft = look.words(size: Fonts.small, line: Fonts.lineSmall, colour: look.colours.soft), shade = lens.shadeIn(look.colours), sum = lens.sum;
    if (shade == null) return const SizedBox(height: Fonts.lineSmall);
    final numbers = soft.copyWith(fontFeatures: const [FontFeature.tabularFigures()]), odd = (sum?.nan ?? 0) + (sum?.endless ?? 0);
    return Row(mainAxisAlignment: MainAxisAlignment.spaceBetween, spacing: Gaps.m, children: [
      Flexible(flex: 3, child: Wrap(spacing: Gaps.s, runSpacing: Gaps.xs, crossAxisAlignment: WrapCrossAlignment.center, children: [
        if (lens.type == 'bool') ...[_Swatch((canvas, box) => canvas.drawRect(box, Paint()..color = shade.colourOf(0))), Text('false', style: soft), _Swatch((canvas, box) => canvas.drawRect(box, Paint()..color = shade.colourOf(1))), Text('true', style: soft)]
        else ...[
          Text('${lens.isMiddle ? 'under ' : ''}${numberWords(shade.from)}', style: numbers),
          _Swatch((canvas, box) => canvas.drawRect(box, Paint()..shader = LinearGradient(colors: [for (var i = 0; i <= 16; i++) shade.colourOf(shade.from + i / 16 * (shade.to - shade.from))]).createShader(box)), wide: 120),
          Text('${lens.isMiddle ? 'over ' : ''}${numberWords(shade.to)}', style: numbers),
        ],
        if (odd > 0) ...[const SizedBox(width: Gaps.xs), _Swatch((canvas, box) => oddHatch(canvas, box, look.colours)), Text('no number', style: soft)],
        if ((sum?.missing ?? 0) > 0) ...[const SizedBox(width: Gaps.xs), _Swatch((canvas, box) => goneHatch(canvas, box, look.colours)), Text('not in the file', style: soft)],
      ])),
      Flexible(flex: 4, child: ListenableBuilder(listenable: Listenable.merge([over, lens.cellsToned]), builder: (_, _) => Text(
        _under(over.value), textAlign: TextAlign.right, maxLines: 1, overflow: TextOverflow.ellipsis, style: over.value == null ? soft : numbers.copyWith(color: look.colours.text),
      ))),
    ]);
  }

  String _under(Cell? cell) {
    final cells = lens.cells;
    if (cells == null) return '';
    if (cell == null) return _each(cells);
    if (!cells.has(cell.row, cell.column)) return '';
    final place = cells.placeOf(cell.row, cell.column);
    String part(String name, int at, int from, int step, int all) => step == 1 ? '$name ${inGroups(at)}' : '${name}s ${inGroups(from + (at - from) ~/ step * step)} to ${inGroups(min(all, from + ((at - from) ~/ step + 1) * step) - 1)}';
    final where = '${part('row', cell.row, cells.fromRow, cells.stepDown, lens.sight.rows)}, ${part('column', cell.column, cells.fromColumn, cells.stepAcross, lens.sight.columns)}';
    final low = numberWords(cells.low[place]), top = numberWords(cells.top[place]);
    final said = cells.values != null && !cells.values![place].isNaN ? numberWords(cells.values![place]) : cells.isEmpty(place) ? (cells.isOdd(place) ? 'no number' : 'not in the file') : low == top ? low : '$low to $top';
    return '$where:  $said${cells.isOdd(place) && !cells.isEmpty(place) ? ', and some are no number' : ''}';
  }

  /// What one sees, while the pointer is elsewhere.
  String _each(Cells cells) => cells.isSingle ? (lens.sight.isReadable ? '' : 'Each place is one number') : 'Each place stands for ${inGroups(cells.stepDown * cells.stepAcross)} numbers';
}

class _Swatch extends StatelessWidget {
  const _Swatch(this.draw, {this.wide = 14});
  final void Function(Canvas canvas, Rect box) draw;
  final double wide;

  @override
  Widget build(BuildContext context) => CustomPaint(size: Size(wide, 9), painter: _SwatchPainter(draw));
}

class _SwatchPainter extends CustomPainter {
  const _SwatchPainter(this.draw);
  final void Function(Canvas canvas, Rect box) draw;

  @override
  void paint(Canvas canvas, Size size) {
    canvas.clipRRect(RRect.fromRectAndRadius(Offset.zero & size, const Radius.circular(Shapes.lineChosen)));
    draw(canvas, Offset.zero & size);
  }

  @override
  bool shouldRepaint(_SwatchPainter old) => true;
}

/// Words that were laid out once. Many cells say the same.
class _Letters {
  final _all = <(String, Color, double), TextPainter>{};
  Look? _look;

  TextPainter of(String words, Color colour, Look look, {double size = Fonts.small}) {
    if (!identical(_look, look) || _all.length > 4000) clear();
    _look = look;
    return _all[(words, colour, size)] ??= TextPainter(
      text: TextSpan(text: words, style: look.words(size: size, colour: colour).copyWith(fontFeatures: const [FontFeature.tabularFigures()])), textDirection: TextDirection.ltr, maxLines: 1,
    )..layout();
  }

  void clear() {
    for (final one in _all.values) {
      one.dispose();
    }
    _all.clear();
  }
}

class _PlanePainter extends CustomPainter {
  _PlanePainter(this.lens, this.look, this.letters, {required this.edges})
    : cell = lens.chosenCell, super(repaint: Listenable.merge([lens.sight, lens.cellsToned, lens.wholeToned]));
  final PlaneLens lens;
  final Look look;
  final _Letters letters;
  final EdgeInsets edges;
  final Cell? cell;

  @override
  void paint(Canvas canvas, Size size) {
    final sight = lens.sight, colours = look.colours;
    if (sight.room.isEmpty) return;
    canvas
      ..save()
      ..translate(edges.left, edges.top);
    final room = Offset.zero & sight.room, box = sight.box.intersect(room);
    canvas
      ..save()
      ..clipRect(room);
    final now = lens.cellsToned.now, whole = lens.wholeToned.now;
    if ((now?.cells.hasOdd ?? false) || (whole?.cells.hasOdd ?? false)) oddHatch(canvas, box.deflate(0.5), colours);
    // What did not come yet shows as it is from far away.
    final fine = now == null ? Rect.zero : _rectOf(now.cells);
    if (whole != null && !_holds(fine, box)) {
      canvas
        ..save()
        ..clipRect(fine, clipOp: ui.ClipOp.difference);
      _draw(canvas, whole);
      canvas.restore();
    }
    if (now != null) {
      _draw(canvas, now);
      _drawCells(canvas, now.cells);
    }
    for (final part in [...?now?.cells.missing]) {
      goneHatch(canvas, sight.rectOf(part.top.toInt(), part.bottom.toInt(), part.left.toInt(), part.right.toInt()).intersect(room), colours);
    }
    _drawChosen(canvas);
    canvas.restore();
    lens.isScan ? _drawSides(canvas) : _drawRulers(canvas);
    canvas.restore();
  }

  static bool _holds(Rect one, Rect other) => one.left <= other.left && one.top <= other.top && one.right >= other.right && one.bottom >= other.bottom;

  Rect _rectOf(Cells cells) => lens.sight.rectOf(cells.fromRow, cells.toRow, cells.fromColumn, cells.toColumn);

  void _draw(Canvas canvas, ({ui.Image image, Cells cells}) picture) {
    final (:image, :cells) = picture;
    final sight = lens.sight, to = _rectOf(cells);
    // The last place can stand for fewer numbers than the others, and then only a part of it is drawn.
    final from = Rect.fromLTWH(0, 0, (cells.toColumn - cells.fromColumn) / cells.stepAcross, (cells.toRow - cells.fromRow) / cells.stepDown);
    canvas
      ..save()
      ..translate(to.center.dx, to.center.dy)
      ..scale(sight.isBackward ? -1 : 1, sight.isUpward ? -1 : 1);
    // Smaller than a point of the screen, they are put together. Larger, each one has its edges.
    final isSmall = to.width / from.width < 1 || to.height / from.height < 1;
    canvas
      ..drawImageRect(image, from, Rect.fromCenter(center: Offset.zero, width: to.width, height: to.height), Paint()..filterQuality = isSmall ? FilterQuality.medium : FilterQuality.none)
      ..restore();
  }

  /// Lines between the cells, and their numbers once there is room for them.
  void _drawCells(Canvas canvas, Cells cells) {
    final sight = lens.sight, size = sight.cell;
    if (!cells.isSingle || size.width < 10 || size.height < 10) return;
    final (:fromRow, :toRow, :fromColumn, :toColumn) = sight.seen();
    final line = Paint()..color = look.colours.panel;
    final part = sight.rectOf(fromRow, toRow, fromColumn, toColumn);
    for (var row = 0; row <= toRow - fromRow; row++) {
      canvas.drawRect(Rect.fromLTWH(part.left, part.top + row * size.height - 0.5, part.width, 1), line);
    }
    for (var column = 0; column <= toColumn - fromColumn; column++) {
      canvas.drawRect(Rect.fromLTWH(part.left + column * size.width - 0.5, part.top, 1, part.height), line);
    }
    final shade = lens.shadeIn(look.colours), values = cells.values;
    if (!sight.isReadable || shade == null || values == null) return;
    for (var row = max(fromRow, cells.fromRow); row < min(toRow, cells.toRow); row++) {
      for (var column = max(fromColumn, cells.fromColumn); column < min(toColumn, cells.toColumn); column++) {
        final place = cells.placeOf(row, column), value = values[place];
        if (cells.isEmpty(place) && !cells.isOdd(place)) continue;
        final isOdd = !value.isFinite, box = sight.rectOf(row, row + 1, column, column + 1);
        final words = letters.of(lens.type == 'bool' ? (value == 0 ? 'no' : 'yes') : cellWords(value), isOdd ? look.colours.note : shade.inkOn(value), look), at = Offset(box.center.dx - words.width / 2, box.center.dy - words.height / 2);
        // Lines behind letters are hard to read.
        if (isOdd) canvas.drawRect((at & words.size).inflate(2), Paint()..color = look.colours.panel);
        if (words.width <= box.width) words.paint(canvas, at);
      }
    }
  }

  /// Two lines that cross there, and a box around the cell. It is seen on every colour.
  void _drawChosen(Canvas canvas) {
    if (cell case (:final row, :final column)) {
      final sight = lens.sight, box = sight.rectOf(row, row + 1, column, column + 1), at = box.center, all = sight.box.intersect(Offset.zero & sight.room);
      // Of a tiny cell, one sees a ring around it.
      final seen = Rect.fromCenter(center: at, width: max(12, box.width + 2), height: max(12, box.height + 2));
      Paint line(Color colour, double wide) => Paint()
        ..color = colour
        ..style = PaintingStyle.stroke
        ..strokeWidth = wide;
      final long = Path()
        ..moveTo(all.left, at.dy)
        ..lineTo(seen.left, at.dy)
        ..moveTo(seen.right, at.dy)
        ..lineTo(all.right, at.dy)
        ..moveTo(at.dx, all.top)
        ..lineTo(at.dx, seen.top)
        ..moveTo(at.dx, seen.bottom)
        ..lineTo(at.dx, all.bottom);
      if (box.width < 24) canvas.drawPath(long, line(look.colours.text.withValues(alpha: 0.35), 1));
      canvas
        ..drawRect(seen.inflate(1), line(look.colours.panel, 4))
        ..drawRect(seen.inflate(1), line(look.colours.main, 2));
    }
  }

  /// The numbers of the rows and columns, counted from 0 as the file does.
  void _drawRulers(Canvas canvas) {
    final sight = lens.sight, box = sight.box, cell = sight.cell, soft = look.colours.soft, main = look.colours.main;
    final (:fromRow, :toRow, :fromColumn, :toColumn) = sight.seen();
    final across = max(1, stepFor((toColumn - fromColumn).toDouble(), max(1, sight.room.width ~/ 60)).round()), down = max(1, stepFor((toRow - fromRow).toDouble(), max(1, sight.room.height ~/ 32)).round());
    final top = max(0.0, box.top), left = max(0.0, box.left);
    double middleOf(int at, bool isRow) => isRow ? sight.rectOf(at, at + 1, 0, 1).center.dy : sight.rectOf(0, 1, at, at + 1).center.dx;
    void write(int at, bool isRow, {bool isChosen = false}) {
      final middle = middleOf(at, isRow), words = letters.of(inGroups(at), isChosen ? main : soft, look);
      // The picked one has its own words there.
      final chosen = isRow ? this.cell?.row : this.cell?.column;
      if (!isChosen && chosen != null && (middleOf(chosen, isRow) - middle).abs() < (isRow ? words.height : words.width + Gaps.s)) return;
      if (middle < 0 || middle > (isRow ? sight.room.height : sight.room.width)) return;
      words.paint(canvas, isRow ? Offset(left - words.width - Gaps.s, middle - words.height / 2) : Offset(middle - words.width / 2, top - words.height - 2));
    }

    for (var row = (fromRow / down).ceil() * down; row < toRow; row += down) {
      write(row, true);
    }
    for (var column = (fromColumn / across).ceil() * across; column < toColumn; column += across) {
      write(column, false);
    }
    if (cell.isEmpty) return;
    if (this.cell case (:final row, :final column)) {
      write(row, true, isChosen: true);
      write(column, false, isChosen: true);
    }
  }

  /// Which side of the body is where, and how long something is.
  void _drawSides(Canvas canvas) {
    final sight = lens.sight, room = Offset.zero & sight.room, box = sight.box.intersect(room), colours = look.colours, down = lens.sides.elementAtOrNull(lens.down), across = lens.sides.elementAtOrNull(lens.across);
    void write(String? words, Alignment at) {
      if (words == null) return;
      final letters = this.letters.of(words, colours.text, look), size = Size(letters.width + 2 * Gaps.xs, letters.height), inner = box.deflate(Gaps.xs);
      final place = at.inscribe(size, inner);
      canvas.drawRRect(RRect.fromRectAndRadius(place, const Radius.circular(Shapes.roundWell)), Paint()..color = colours.panel.withValues(alpha: 0.85));
      letters.paint(canvas, place.topLeft + const Offset(Gaps.xs, 0));
    }

    if (down != null && across != null) {
      write(sight.isUpward ? down.to : down.from, Alignment.topCenter);
      write(sight.isUpward ? down.from : down.to, Alignment.bottomCenter);
      write(sight.isBackward ? across.to : across.from, Alignment.centerLeft);
      write(sight.isBackward ? across.from : across.to, Alignment.centerRight);
    }
    final step = across?.step, unit = lens.unit;
    if (step == null || unit == null || box.width < 160) return;
    final each = step / sight.cell.width, long = stepFor(120 * each, 2), wide = long / each, words = letters.of('${numberWords(long)} $unit', colours.text, look);
    final bar = Rect.fromLTWH(box.left + Gaps.s, box.bottom - Gaps.s - words.height - 10, max(wide, words.width) + 2 * Gaps.s, words.height + 10);
    canvas
      ..drawRRect(RRect.fromRectAndRadius(bar, const Radius.circular(Shapes.roundWell)), Paint()..color = colours.panel.withValues(alpha: 0.85))
      ..drawRect(Rect.fromLTWH(bar.left + Gaps.s, bar.bottom - 6, wide, 2), Paint()..color = colours.text);
    words.paint(canvas, bar.topLeft + const Offset(Gaps.s, 2));
  }

  @override
  bool shouldRepaint(_PlanePainter old) => true;
}
