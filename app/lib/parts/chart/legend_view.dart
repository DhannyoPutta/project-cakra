// What stands above a chart and says what its colours, sizes and lines mean.

import 'dart:math';

import 'package:flutter/widgets.dart';

import '../../look/theme.dart';
import '../../look/wear.dart';
import '../press.dart';
import 'figure.dart';
import 'network.dart' show signOf;
import 'paper.dart';
import 'pieces.dart';
import 'plot.dart' show PlotKey;
import 'swarms.dart';
import 'threads.dart' show isThreadDashed;
import 'tip.dart' show Swatch;
import 'words.dart' show Written;

/// The parts of a chart in their order. `legend` is `top`, `bottom`, `right` or `none`.
class WithLegend extends StatelessWidget {
  const WithLegend({super.key, required this.legend, required this.beside, required this.child});
  final String legend;
  final List<Widget> beside;
  final Widget child;

  @override
  Widget build(BuildContext context) => legend == 'right' && beside.isNotEmpty
      ? LayoutBuilder(builder: (context, room) => Row(
          crossAxisAlignment: CrossAxisAlignment.start, spacing: Gaps.s,
          children: [Expanded(child: child), for (final one in beside.reversed) ConstrainedBox(constraints: BoxConstraints(maxWidth: 0.4 * room.maxWidth), child: one)],
        ))
      : Column(
          mainAxisSize: MainAxisSize.min, crossAxisAlignment: CrossAxisAlignment.stretch, spacing: Gaps.s,
          children: [if (legend != 'bottom') ...beside, child, if (legend == 'bottom') ...beside],
        );
}

/// One name of a legend with its colour. `kind` is what its marks are.
typedef Name = ({String words, String colour, String? kind, bool? isShown});

/// What each colour is. A press leaves one out, and the rest gets its room.
class LegendView extends StatelessWidget {
  const LegendView({super.key, required this.names, required this.paper, this.onTurn, this.isBelow = false});

  /// All series of a chart, without those that are `hidden`.
  LegendView.of(Chart chart, {super.key, required Set<int> hidden, required this.paper, this.onTurn, this.isBelow = false}) : names = _namesOf(chart, hidden);

  final List<Name> names;
  final Paper paper;
  final void Function(int index)? onTurn;

  /// One stands below the other.
  final bool isBelow;

  static List<Name> _namesOf(Chart chart, Set<int> hidden) {
    final marks = chart.marks, bars = chart.bars;
    final isMoves = marks.any((mark) => mark.is_ == 'moves'), isLinks = marks.any((mark) => mark.is_ == 'links');
    return [
      for (final (i, one) in chart.series.indexed)
        if (marks.where((mark) => mark.hasSeries && mark.series == i).firstOrNull case final mark)
          (
            words: [one.name, ?one.note].join(' '), colour: one.colour, isShown: mark == null ? null : !hidden.contains(i),
            kind: switch (mark?.is_) {
              _ when isMoves => 'dots',
              _ when isLinks => signOf(one, i),
              'threads' => isThreadDashed(i, one.isDashed) ? 'dashes' : 'line',
              // Areas on each other are as strong as bars.
              'line' when mark!.flag('is_filled') && bars != 'beside' => 'bars',
              final kind => kind,
            },
          ),
    ];
  }

  @override
  Widget build(BuildContext context) {
    final all = [for (final (i, name) in names.indexed) _item(context, i, name)];
    // The first one stands exactly below the title.
    return Transform.translate(
      offset: const Offset(-Gaps.xs, 0),
      child: isBelow
          ? Column(crossAxisAlignment: CrossAxisAlignment.start, mainAxisSize: MainAxisSize.min, children: all)
          : Wrap(spacing: Gaps.xs, children: all),
    );
  }

  Widget _item(BuildContext context, int at, Name name) {
    final look = Look.of(context), colours = look.colours;
    Widget words({required bool isOver, bool isShown = true}) => Opacity(
      opacity: isShown ? 1 : 0.45,
      child: Container(
        padding: const EdgeInsets.symmetric(horizontal: Gaps.xs),
        decoration: BoxDecoration(color: isOver ? colours.hover : null, borderRadius: BorderRadius.circular(Shapes.roundItem)),
        child: Text.rich(
          TextSpan(children: [
            WidgetSpan(
              alignment: _isLine(name.kind) ? PlaceholderAlignment.middle : PlaceholderAlignment.baseline, baseline: TextBaseline.alphabetic,
              child: Padding(padding: const EdgeInsets.only(right: Gaps.s), child: _Mark(name.kind, paper.show(inkOf(name.colour)))),
            ),
            TextSpan(text: name.words),
          ]),
          style: look.words(line: Heights.low, colour: isOver ? colours.text : colours.soft, decoration: isShown ? null : TextDecoration.lineThrough),
        ),
      ),
    );
    final turn = onTurn, isShown = name.isShown;
    if (turn == null || isShown == null) return words(isOver: false);
    return Press(
      onPress: () => turn(at), isOn: isShown, about: name.words, round: Shapes.roundItem, ring: 0, builder: (context, now) => words(isOver: now.isOver, isShown: isShown),
    );
  }
}

bool _isLine(String? kind) => kind == 'line' || kind == 'ranks' || kind == 'dashes';

/// The colour of a series as its marks look.
class _Mark extends StatelessWidget {
  const _Mark(this.kind, this.colour);
  final String? kind;
  final Color colour;

  @override
  Widget build(BuildContext context) => switch (kind) {
    'line' || 'ranks' => Swatch(colour, wide: 12, high: 3),
    'dashes' => Row(mainAxisSize: MainAxisSize.min, spacing: 4, children: [Swatch(colour, wide: 5, high: 3, round: 0), Swatch(colour, wide: 5, high: 3, round: 0)]),
    'area' => Swatch(colour.withValues(alpha: 0.4)),
    'dots' || 'bubbles' || 'dot' || 'ring' => Swatch(colour, wide: 7, high: 7, round: 3.5),
    'triangle' => CustomPaint(size: const Size(9, 9), painter: PiecesPainter([PathPiece('M4.5,0L9,9L0,9z', fill: colour)])),
    _ => Swatch(colour),
  };
}

/// A line of soft words with something between them.
class _Line extends StatelessWidget {
  const _Line({required this.children, this.gap = Gaps.s});
  final List<Widget> children;
  final double gap;

  @override
  Widget build(BuildContext context) {
    final look = Look.of(context);
    return ConstrainedBox(
      constraints: const BoxConstraints(minHeight: Heights.low),
      child: DefaultTextStyle(
        style: look.words(colour: look.colours.soft).copyWith(fontFeatures: const [FontFeature.tabularFigures()]),
        child: Row(mainAxisSize: MainAxisSize.min, spacing: gap, children: children),
      ),
    );
  }
}

/// What the weakest and the strongest colour stand for.
class AmountsView extends StatelessWidget {
  const AmountsView({super.key, required this.ramp, required this.own, required this.written, required this.paper, this.isOpen = false});
  final Ramp ramp;
  final Amounts? own;
  final Written written;
  final Paper paper;

  /// Whether something can be less or more than the ends.
  final bool isOpen;

  /// A few of them are enough for the eye.
  static const _stops = 12;

  @override
  Widget build(BuildContext context) {
    final Ramp(:from, :to, :name) = ramp;
    final isUsual = own == null && ramp.middle == null;
    return _Line(children: [
      Text('${isOpen ? 'under ' : ''}${written(from)}'),
      _Ramp([for (var i = 0; i <= _stops; i++) paper.show(isUsual ? paper.amountOf('main', i / _stops).fill : paper.amountOn(ramp, own, from + i / _stops * (to - from)).fill)]),
      Flexible(child: Text('${isOpen ? 'over ' : ''}${written(to)} $name'.trimRight())),
    ]);
  }
}

class _Ramp extends StatelessWidget {
  const _Ramp(this.colours);
  final List<Color> colours;

  @override
  Widget build(BuildContext context) => SizedBox(
    width: 96, height: 9,
    child: DecoratedBox(decoration: BoxDecoration(gradient: LinearGradient(colors: colours), borderRadius: BorderRadius.circular(Shapes.lineChosen))),
  );
}

/// For a picture of a sound.
class QuietLoud extends StatelessWidget {
  const QuietLoud({super.key, required this.paper});
  final Paper paper;

  @override
  Widget build(BuildContext context) =>
      _Line(children: [const Text('quiet'), _Ramp([for (var i = 0; i <= 12; i++) paper.show(paper.amountOf('main', i / 12).fill)]), const Text('loud')]);
}

/// What the size and the colour of a point say.
class LowHigh extends StatelessWidget {
  const LowHigh({super.key, required this.paper});
  final Paper paper;

  @override
  Widget build(BuildContext context) => _Line(gap: 5, children: [
    const Text('low value'),
    for (final strength in const [0.0, 0.25, 0.5, 0.75, 1.0]) Swatch(paper.show(swarmPaint(paper, strength)), wide: 2 * halfOf(strength), high: 2 * halfOf(strength), round: halfOf(strength)),
    const Text('high value'),
  ]);
}

/// What an arrow or a line of this kind stands for.
class KeyLine extends StatelessWidget {
  const KeyLine(this.of, {super.key, required this.paper});
  final PlotKey of;
  final Paper paper;

  @override
  Widget build(BuildContext context) {
    final (:wide, :path, :colour, :words, :isDashed) = of;
    final ink = paper.show(colour);
    return _Line(children: [
      CustomPaint(
        size: Size(max(0, wide), 10),
        painter: PiecesPainter([
          isDashed
              ? PathPiece(path, stroke: ink, thick: Shapes.lineRule, dashes: Shapes.dashRule)
              : PathPiece(path, stroke: ink, thick: Shapes.lineSeries, isRound: true, hasRoundEnds: true),
        ]),
      ),
      Flexible(child: Text(words)),
    ]);
  }
}
