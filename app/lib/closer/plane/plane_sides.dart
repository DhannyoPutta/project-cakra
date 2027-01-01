// Around the plane: which one of many it is and what stands out on the left, all of it small below,
// and the picked number on the right.

import 'dart:math';

import 'package:flutter/widgets.dart';

import '../../look/theme.dart';
import '../../look/wear.dart';
import '../../parts/button.dart';
import '../../parts/chart/words.dart' show numberWords, percentWords;
import '../../parts/choice.dart';
import '../../parts/list.dart';
import '../../parts/scrolled.dart';
import '../../parts/slider.dart';
import '../../state.dart' show inGroups, large, sentence;
import '../around.dart';
import 'cells.dart';
import 'plane_lens.dart';
import 'plane_view.dart' show goneHatch, oddHatch;

class PlaneGroups extends StatelessWidget {
  const PlaneGroups(this.lens, {super.key});
  final PlaneLens lens;

  @override
  Widget build(BuildContext context) {
    final PlaneLens(:sum, :asks, :trouble, :others, :shape, :at) = lens;
    final lost = lens.all - lens.there;
    return sideOf(about: 'What is in it', [
      if (asks != null) MayRead(asks: asks, does: 'Show all of it', onYes: lens.sayYes),
      if (trouble != null) Note(sentence(large(trouble))),
      if (lost > 0) Note('The file ends early: ${inGroups(lost)} of its ${inGroups(lens.all)} numbers are not there.'),
      if (lens.isScan) ..._views else if (shape.length > 2) ..._directions,
      for (final axis in others) ...[
        SideTitle(_titleOf(axis)),
        Slider(
          words: _titleOf(axis), value: at[axis], from: 0, to: shape[axis] - 1, width: 108, say: (value) => _placeOf(axis, value.toInt()),
          onSlide: (value) => lens.go(axis, value.toInt()),
        ),
      ],
      const SideTitle('Colours'),
      if (sum == null) const Note('They stand for what shows now, because nobody has read all of it.', below: 0)
      else Align(alignment: Alignment.centerLeft, child: OneOf<String>(
        words: 'What the colours stand for', isLow: true, value: lens.reach, all: const [('all', 'All values'), ('middle', 'Middle 98%')], onPick: (next) => lens.reach = next,
      )),
      if (sum != null && lens.reach == 'middle') Padding(padding: const EdgeInsets.only(top: Gaps.xs), child: Note(
        lens.isMiddle ? 'The highest and the lowest 1% are beyond it. They have the last colour on their side.' : 'The middle 98% are all the same number, so the colours stand for all values.', below: 0)),
      const SizedBox(height: Gaps.xs),
      if (others.isNotEmpty) Tick(lens.isScan ? 'The same in all slices' : 'The same for all of the file', isOn: lens.isForAll, onTurn: (isOn) => lens.forAll(isOn: isOn)),
      if (lens.asksForAll case final asks?) Padding(padding: const EdgeInsets.symmetric(vertical: Gaps.s), child: MayRead(asks: asks, does: 'Read all of it', onYes: lens.sayYesForAll)),
      if (lens.isReadingAll) const Note('Reading all of it. Until then, each has its own colours.'),
      if (lens.canBeTwoSided) Tick('Two colours around 0', isOn: lens.isTwoSided, onTurn: (isOn) => lens.twoSided(isOn: isOn)),
      if (sum != null) ...[
        const SideTitle('Go to'),
        if (sum.highAt case final at?) _go('Highest', numberWords(sum.high!), at),
        if (sum.lowAt case final at?) _go('Lowest', numberWords(sum.low!), at),
        if (sum.oddAt case final at?) _go('First without a number', '', at, said: [if (sum.nan > 0) '${inGroups(sum.nan)} not a number (NaN)', if (sum.endless > 0) '${inGroups(sum.endless)} infinite'].join(', ')),
        if (sum.rows.isNotEmpty) ...[const SideTitle('Rows that stand out'), for (final one in sum.rows) _unusual('Row', one, (row: one.at, column: _middleOf(lens.sight.columns)))],
        if (sum.columns.isNotEmpty) ...[const SideTitle('Columns that stand out'), for (final one in sum.columns) _unusual('Column', one, (row: _middleOf(lens.sight.rows), column: one.at))],
      ],
    ]);
  }

  static int _middleOf(int many) => many ~/ 2;

  List<Widget> get _views => [
    const SideTitle('Seen from'),
    for (final MapEntry(:key, :value) in lens.views.entries) SideRow(large(key.replaceFirst('From ', '').replaceFirst('the ', '')), many: '', isOn: lens.view == key, onPress: () => lens.turn(down: value.$1, across: value.$2)),
    if (!lens.knowsSides) const Note('The file does not say which side of the body is which.'),
  ];

  /// Which two directions show.
  List<Widget> get _directions => [
    const SideTitle('Down and across'),
    for (final (name, value, isDown) in [('Down', lens.down, true), ('Across', lens.across, false)]) Padding(
      padding: const EdgeInsets.only(bottom: Gaps.xs),
      child: PickList(
        words: name, isLow: true, value: '$value', width: double.infinity, all: [for (var axis = 0; axis < lens.shape.length; axis++) Choice('$axis', words: '$name: axis $axis, ${inGroups(lens.shape[axis])} long')],
        onPick: (next) => isDown ? lens.turn(down: int.parse(next)) : lens.turn(across: int.parse(next)),
      ),
    ),
  ];

  /// In a scan, the direction that one looks along is the depth.
  String _titleOf(int axis) => lens.isScan && axis < 3 ? 'Depth' : lens.nameOf(axis);

  String _placeOf(int axis, int place) => '${inGroups(place)} of ${inGroups(lens.shape[axis] - 1)}';

  Widget _go(String name, String many, Cell at, {String? said}) => SideRow(name, many: many, said: said, isOn: lens.chosenCell == at, onPress: () => lens.goTo(at.row, at.column));

  static const _whys = {'high': 'far higher than the others', 'low': 'far lower than the others', 'same': 'one number everywhere', 'none': 'no numbers in it'};
  Widget _unusual(String name, Unusual one, Cell to) => SideRow(
    '$name ${inGroups(one.at)}', many: one.mean == null ? '' : 'Ø ${numberWords(one.mean!)}', said: _whys[one.why], onPress: () => lens.goTo(to.row, to.column),
  );
}

/// All of the plane, with a box around what shows, and how its values are spread.
class PlaneOverview extends StatelessWidget {
  const PlaneOverview(this.lens, {super.key});
  final PlaneLens lens;

  @override
  Widget build(BuildContext context) {
    final look = Look.of(context), soft = look.words(size: Fonts.small, line: Fonts.lineSmall, colour: look.colours.soft), sight = lens.sight, sum = lens.sum;
    if (lens.isEmpty) return const SizedBox();
    if (lens.asks case final asks? when sum == null) {
      return Padding(padding: const EdgeInsets.all(Gaps.m), child: MayRead(asks: asks, does: 'Show all of it', onYes: lens.sayYes));
    }
    return Padding(
      padding: const EdgeInsets.fromLTRB(Gaps.m, Gaps.s, Gaps.m, Gaps.s),
      child: Column(crossAxisAlignment: CrossAxisAlignment.stretch, spacing: Gaps.xs, children: [
        Row(children: [
          Expanded(child: ListenableBuilder(listenable: sight, builder: (_, _) => Text(_seen, maxLines: 1, overflow: TextOverflow.ellipsis, style: soft))),
          if (sum != null) Text(_spreadWords(sum), style: soft),
        ]),
        Expanded(child: Row(spacing: Gaps.xl, children: [
          _Small(lens),
          if (sum != null && sum.numbers > 0) Expanded(child: Semantics(
            image: true, label: 'How the values are spread', value: _spreadWords(sum),
            child: CustomPaint(size: Size.infinite, painter: _SpreadPainter(lens, look)),
          )),
        ])),
      ]),
    );
  }

  String get _seen {
    final sight = lens.sight;
    final (:fromRow, :toRow, :fromColumn, :toColumn) = sight.seen();
    if (toRow - fromRow == sight.rows && toColumn - fromColumn == sight.columns) return 'You see all of it';
    return 'You see rows ${inGroups(fromRow)} to ${inGroups(toRow - 1)}, columns ${inGroups(fromColumn)} to ${inGroups(toColumn - 1)}';
  }

  String _spreadWords(Sum sum) {
    final ends = lens.isMiddle && !lens.isForAll ? 'in the middle 98%' : 'from the lowest to the highest';
    return sum.sorted < sum.numbers ? 'Values $ends, counted in ${percentWords(sum.sorted / sum.numbers * 100)} of them' : 'Values $ends';
  }
}

class _Small extends StatelessWidget {
  const _Small(this.lens);
  final PlaneLens lens;

  static const _widest = 280.0;

  void _go(Offset at, Size size) => lens.sight.look(middle: Offset(at.dx / size.width * lens.sight.columns, at.dy / size.height * lens.sight.rows));

  @override
  Widget build(BuildContext context) => LayoutBuilder(builder: (context, box) {
    final sight = lens.sight, whole = Size(sight.columns.toDouble(), sight.rows * sight.ratio);
    final high = box.maxHeight;
    var size = applyBoxFit(BoxFit.contain, whole, Size(_widest, high)).destination;
    // A very long one would be only a line.
    if (!sight.isTrue) size = Size(max(size.width, high / 2), max(size.height, high / 3));
    return Center(widthFactor: 1, child: Listener(
      onPointerDown: (event) => _go(event.localPosition, size), onPointerMove: (event) => _go(event.localPosition, size),
      child: Semantics(label: 'All of the plane', child: CustomPaint(size: size, painter: _SmallPainter(lens, Look.of(context)))),
    ));
  });
}

class _SmallPainter extends CustomPainter {
  _SmallPainter(this.lens, this.look) : super(repaint: Listenable.merge([lens.sight, lens.wholeToned]));
  final PlaneLens lens;
  final Look look;

  @override
  void paint(Canvas canvas, Size size) {
    final sight = lens.sight, now = lens.wholeToned.now, all = Offset.zero & size;
    if (now == null) return;
    final (:image, :cells) = now;
    if (cells.hasOdd) oddHatch(canvas, all.deflate(0.5), look.colours);
    canvas
      ..save()
      ..translate(size.width / 2, size.height / 2)
      ..scale(sight.isBackward ? -1 : 1, sight.isUpward ? -1 : 1)
      ..drawImageRect(
        image, Rect.fromLTWH(0, 0, sight.columns / cells.stepAcross, sight.rows / cells.stepDown), Rect.fromCenter(center: Offset.zero, width: size.width, height: size.height),
        Paint()..filterQuality = FilterQuality.medium)
      ..restore();
    final wide = size.width / sight.columns, high = size.height / sight.rows;
    for (final gone in cells.missing) {
      final part = Rect.fromLTRB(gone.left * wide, gone.top * high, gone.right * wide, gone.bottom * high);
      goneHatch(canvas, Rect.fromLTRB(sight.isBackward ? size.width - part.right : part.left, sight.isUpward ? size.height - part.bottom : part.top,
        sight.isBackward ? size.width - part.left : part.right, sight.isUpward ? size.height - part.top : part.bottom), look.colours);
    }
    if (sight.zoom == 1) return;
    final box = sight.box, room = sight.room;
    Rect part = Rect.fromLTRB(-box.left / box.width, -box.top / box.height, (room.width - box.left) / box.width, (room.height - box.top) / box.height).intersect(const Rect.fromLTWH(0, 0, 1, 1));
    part = Rect.fromLTRB(part.left * size.width, part.top * size.height, part.right * size.width, part.bottom * size.height);
    // Of a huge plane, the box would be too small to see.
    part = Rect.fromCenter(center: part.center, width: max(6, part.width), height: max(6, part.height));
    Paint line(Color colour, double wide) => Paint()
      ..color = colour
      ..style = PaintingStyle.stroke
      ..strokeWidth = wide;
    canvas
      ..drawRect(part, line(look.colours.panel, 4))
      ..drawRect(part, line(look.colours.main, 2));
  }

  @override
  bool shouldRepaint(_SmallPainter old) => old.lens != lens || old.look != look;
}

/// How many values there are of each size, in the colours that they have on the stage.
class _SpreadPainter extends CustomPainter {
  _SpreadPainter(this.lens, this.look) : sum = lens.sum!, shade = lens.shadeIn(look.colours), isMiddle = lens.isMiddle && !lens.isForAll;
  final PlaneLens lens;
  final Look look;
  final Sum sum;
  final Shade? shade;
  final bool isMiddle;

  @override
  void paint(Canvas canvas, Size size) {
    final bars = isMiddle ? sum.spreadMiddle : sum.spread, low = isMiddle ? sum.middle![0] : sum.low!, high = isMiddle ? sum.middle![1] : sum.high!;
    TextPainter words(String said) => TextPainter(text: TextSpan(text: said, style: look.words(size: Fonts.small, line: Fonts.lineSmall, colour: look.colours.soft)), textDirection: TextDirection.ltr)..layout();
    final from = words(numberWords(low)), to = words(numberWords(high)), tall = size.height - from.height, most = bars.fold(1, max), wide = size.width / max(1, bars.length);
    for (final (i, many) in bars.indexed) {
      if (many == 0) continue;
      // The root of it, because one value that nearly all have would hide the others.
      final tallness = max(1.5, sqrt(many / most) * (tall - 2));
      canvas.drawRect(Rect.fromLTWH(i * wide, tall - tallness, max(1, wide - 0.5), tallness), Paint()..color = _colourOf(low + (high - low) * (i + 0.5) / bars.length));
    }
    canvas.drawRect(Rect.fromLTWH(0, tall, size.width, 1), Paint()..color = look.colours.edge);
    from.paint(canvas, Offset(0, tall));
    if (from.width + to.width + Gaps.s < size.width) to.paint(canvas, Offset(size.width - to.width, tall));
    from.dispose();
    to.dispose();
  }

  /// The weakest ones would not be seen on the ground of the side.
  Color _colourOf(double value) => Color.alphaBlend((shade?.colourOf(value) ?? look.colours.seriesCalm).withValues(alpha: 0.9), look.colours.soft);

  @override
  bool shouldRepaint(_SpreadPainter old) => true;
}

class PlanePicked extends StatelessWidget {
  const PlanePicked(this.lens, {super.key});
  final PlaneLens lens;

  @override
  Widget build(BuildContext context) {
    final look = Look.of(context), chosen = lens.chosen;
    if (chosen == null) return sideOf(const [Note('Click a place to see its number here, with all of its row and its column.')], about: 'Picked');
    final row = chosen.at[lens.down], column = chosen.at[lens.across], isHere = lens.isChosenHere;
    final said = switch (chosen.odd) {
      'nan' => 'not a number', 'above' => 'infinite', 'below' => 'infinite, below 0', 'missing' => 'not in the file', _ => null,
    };
    final value = said ?? (chosen.isKnown ? (lens.scale == null ? chosen.words! : numberWords(chosen.value!)) : '…');
    return sideOf(about: 'Picked', [
      Text(value, style: look.words(size: Fonts.heading, weight: Fonts.strong, isCode: said == null, colour: said == null ? null : look.colours.note)),
      const SizedBox(height: Gaps.s),
      ListenableBuilder(listenable: lens.sight, builder: (_, _) => isHere && lens.sight.shows(row, column) ? const SizedBox() : Padding(padding: const EdgeInsets.only(bottom: Gaps.s), child: Row(spacing: Gaps.s, children: [
        Expanded(child: Text(isHere ? 'It is out of sight now.' : 'It is in another slice.', style: look.words(size: Fonts.calm, line: Fonts.line, colour: look.colours.soft))),
        Button('Show it', isLow: true, onPress: lens.toChosen),
      ]))),
      Facts([
        Facts.one('row', inGroups(row)), Facts.one('column', inGroups(column)),
        for (final axis in lens.others) Facts.one(lens.isScan && axis < 3 ? 'depth' : lens.nameOf(axis).toLowerCase(), inGroups(chosen.at[axis])),
        if (lens.scale case [final by, final plus]? when chosen.words != null) Facts.one('in the file', '${chosen.words}, times ${numberWords(by)}${plus == 0 ? '' : ' plus ${numberWords(plus)}'}'),
        if (chosen.value != null && lens.sum?.mean != null && isHere) Facts.one('average here', numberWords(lens.sum!.mean!)),
      ]),
      if (chosen.row case final cells?) ...[SideTitle('Row ${inGroups(row)}'), _Curve(cells, at: column, isDown: false, all: lens.sight.columns, about: 'All of row $row')],
      if (chosen.column case final cells?) ...[SideTitle('Column ${inGroups(column)}'), _Curve(cells, at: row, isDown: true, all: lens.sight.rows, about: 'All of column $column')],
      const SizedBox(height: Gaps.m),
      Text('Rows and columns are counted from 0.', style: look.words(size: Fonts.small, line: Fonts.lineSmall, colour: look.colours.soft)),
    ]);
  }
}

/// The values of one line, from the lowest to the highest where a place stands for several, and
/// where the picked one is.
class _Curve extends StatelessWidget {
  const _Curve(this.cells, {required this.at, required this.isDown, required this.all, required this.about});
  final Cells cells;
  final int at, all;
  final bool isDown;
  final String about;

  @override
  Widget build(BuildContext context) {
    final ends = cells.ends, look = Look.of(context), soft = look.words(size: Fonts.small, line: Fonts.lineSmall, colour: look.colours.soft);
    if (ends == null) return const Note('There are no numbers in it.');
    return Semantics(image: true, label: about, value: 'from ${numberWords(ends.low)} to ${numberWords(ends.high)}', child: Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
      CustomPaint(size: const Size(double.infinity, 56), painter: _CurvePainter(this, ends.low, ends.high, look)),
      ExcludeSemantics(child: Text('${numberWords(ends.low)} to ${numberWords(ends.high)}', style: soft)),
    ]));
  }
}

class _CurvePainter extends CustomPainter {
  const _CurvePainter(this.of, this.low, this.high, this.look);
  final _Curve of;
  final double low, high;
  final Look look;

  @override
  void paint(Canvas canvas, Size size) {
    final cells = of.cells, step = of.isDown ? cells.stepDown : cells.stepAcross, colours = look.colours;
    double x(double place) => place / of.all * size.width;
    double y(double value) => high > low ? 2 + (size.height - 4) * (1 - (value - low) / (high - low)) : size.height / 2;
    if (low < 0 && high > 0) canvas.drawRect(Rect.fromLTWH(0, y(0), size.width, 1), Paint()..color = colours.edge);
    canvas.drawRect(Rect.fromLTWH(x(of.at + 0.5) - 0.5, 0, 1, size.height), Paint()..color = colours.main);
    final top = Path(), bottom = Path();
    var isOpen = false;
    for (var place = 0; place < cells.low.length; place++) {
      if (cells.isEmpty(place)) {
        isOpen = false;
        continue;
      }
      final at = x((place + 0.5) * step);
      isOpen ? top.lineTo(at, y(cells.top[place])) : top.moveTo(at, y(cells.top[place]));
      isOpen ? bottom.lineTo(at, y(cells.low[place])) : bottom.moveTo(at, y(cells.low[place]));
      if (step > 1) canvas.drawRect(Rect.fromLTRB(at - 0.5, y(cells.top[place]), at + 0.5, y(cells.low[place]) + 0.5), Paint()..color = colours.seriesCalm);
      isOpen = true;
    }
    final line = Paint()
      ..color = colours.text
      ..style = PaintingStyle.stroke
      ..strokeWidth = 1.2;
    canvas.drawPath(top, line);
    if (step > 1) canvas.drawPath(bottom, line);
    // Where it is on the line itself.
    final own = (of.at ~/ step).clamp(0, cells.low.length - 1);
    if (!cells.isEmpty(own)) canvas.drawCircle(Offset(x(of.at + 0.5), y(cells.top[own])), Shapes.pointSmall, Paint()..color = colours.main);
  }

  @override
  bool shouldRepaint(_CurvePainter old) => old.of.cells != of.cells || old.of.at != of.at || old.look != look;
}
