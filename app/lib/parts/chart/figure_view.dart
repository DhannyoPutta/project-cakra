// A chart, drawn by ourselves, because the look is ours and a skin changes it later. It is only a
// picture until the pointer or the keyboard comes to it.

import 'package:flutter/widgets.dart';

import '../../look/theme.dart';
import '../../look/wear.dart';
import '../../named.dart';
import '../button.dart';
import '../saving/passing.dart';
import 'answering.dart';
import 'closer.dart';
import 'figure.dart';
import 'format.dart';
import 'large_view.dart';
import 'legend.dart';
import 'legend_view.dart';
import 'letters.dart';
import 'look.dart';
import 'marked.dart' show lengthWords;
import 'marked_view.dart';
import 'paper.dart';
import 'plot.dart';
import 'sheet.dart' show sheetWritten;
import 'sheet_view.dart';
import 'words.dart';

/// How high a chart is, and how high on the canvas.
const _usual = 162.0, _low = 134.0;

class FigureView extends StatefulWidget {
  const FigureView({
    super.key, required this.figure, required this.title, this.hasNote = false, this.look, this.isShared = false, this.ask, this.askImage, this.isSmall = false,
    this.isFar = false, this.above = 0, this.onShown,
  });

  final Figure figure;
  final String title;

  /// Whether somebody wrote a note below the title. Without it, the figure says what is measured.
  final bool hasNote;

  /// How it looks where it is not as usual.
  final ChartLook? look;

  /// Whether other charts have the same look, which can have names that are not in this one.
  final bool isShared;

  /// Gives what else the row of a point has.
  final AskRow? ask;
  final AskImage? askImage;

  /// For a quick look on the canvas: lower, without the line of values below, and a drag is not for the
  /// chart.
  final bool isSmall;

  /// The canvas is so far away that only the picture shows, without what one cannot read there.
  final bool isFar;

  /// The room between the title and this. What it is about stands closer, as a second line of it.
  final double above;

  /// Hears what shows, with its look, because that is what somebody saves.
  final void Function(Figure figure)? onShown;

  @override
  State<FigureView> createState() => _FigureViewState();
}

class _FigureViewState extends State<FigureView> {
  late Figure _figure;

  void _dress() {
    _figure = widget.look == null ? widget.figure : styled(widget.figure, widget.look!, isShared: widget.isShared);
    if (widget.onShown case final onShown?) {
      final figure = _figure;
      WidgetsBinding.instance.addPostFrameCallback((_) => mounted ? onShown(figure) : null);
    }
  }

  @override
  void initState() {
    super.initState();
    _dress();
  }

  @override
  void didUpdateWidget(FigureView old) {
    super.didUpdateWidget(old);
    if (!identical(old.figure.json, widget.figure.json) || !identical(old.look?.json, widget.look?.json) || old.isShared != widget.isShared) _dress();
  }

  @override
  Widget build(BuildContext context) {
    final FigureView(:title, :hasNote, :ask, :askImage, :isSmall, :isFar, :above) = widget;
    final figure = _figure, kind = figure.is_, now = figure.now;
    // A large number says itself what it is.
    final about = [if (!hasNote && kind != 'number') figure.about, ...figure.leftOut].where((words) => words != '').join(', ');
    final paper = paperOf(Look.of(context).colours);
    if (kind == 'chart') return _ChartView(chart: Chart(figure.json), now: now, about: about, title: title, ask: ask, isSmall: isSmall, isFar: isFar, above: above, paper: paper);
    return _Stacked(above: above, about: about, isFar: isFar, parts: [
      if (kind == 'nothing') SoftLine(figure.why, isFar: isFar),
      if (kind == 'number') LargeView(large: Large(figure.json), about: hasNote ? '' : figure.about, now: now, title: title, isFar: isFar),
      if (kind == 'table') SheetView(sheet: Sheet(figure.json), title: title),
      if (kind == 'text') TextView(text: MarkedText(figure.json), title: title),
      if (kind == 'images' && askImage != null) ImagesView(images: Photos(figure.json), title: title, ask: askImage),
    ], below: isSmall || now.isEmpty ? null : switch (kind) {
      'table' => _NowLine(now, sheetWritten(Sheet(figure.json)), isFar: isFar),
      'images' => _NowLine(now, (value) => lengthWords(Photos(figure.json), value), isFar: isFar),
      _ => null,
    });
  }
}

/// Soft words on a line of their own, which can have names in them.
class SoftLine extends StatelessWidget {
  const SoftLine(this.words, {super.key, this.isFar = false});
  final String words;
  final bool isFar;

  @override
  Widget build(BuildContext context) {
    final look = Look.of(context);
    return _near(isFar, Named(words, style: look.words(colour: look.colours.soft)));
  }
}

/// It keeps its room, so that nothing moves when the canvas comes closer.
Widget _near(bool isFar, Widget child) => Visibility(visible: !isFar, maintainSize: true, maintainState: true, maintainAnimation: true, child: child);

/// All of a figure. `below` stands at the end of the card, on one line with those of the cards beside it.
class _Stacked extends StatelessWidget {
  const _Stacked({required this.above, required this.about, required this.isFar, required this.parts, this.says, this.below});
  final double above;
  final String about;
  final String? says;
  final bool isFar;
  final List<Widget> parts;
  final Widget? below;

  @override
  Widget build(BuildContext context) {
    final lines = [if (about != '') about, ?says];
    final all = Column(
      crossAxisAlignment: CrossAxisAlignment.stretch, mainAxisSize: MainAxisSize.min,
      children: [
        if (lines.isEmpty) SizedBox(height: above),
        for (final one in lines) SoftLine(one, isFar: isFar),
        for (final (i, part) in parts.indexed) Padding(padding: EdgeInsets.only(top: i > 0 || lines.isNotEmpty ? Gaps.s : 0), child: part),
      ],
    );
    final last = below;
    if (last == null) return Align(alignment: Alignment.topLeft, heightFactor: 1, child: all);
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch, mainAxisAlignment: MainAxisAlignment.spaceBetween,
      mainAxisSize: MainAxisSize.min, children: [all, Padding(padding: const EdgeInsets.only(top: Gaps.s), child: last)],
    );
  }
}

/// The values that matter most.
class _NowLine extends StatelessWidget {
  const _NowLine(this.said, this.written, {this.onAll, required this.isFar});
  final List<Said> said;
  final Written written;

  /// Shows all of a chart again.
  final VoidCallback? onAll;
  final bool isFar;

  @override
  Widget build(BuildContext context) {
    final look = Look.of(context), clear = TextStyle(color: look.colours.text);
    final soft = look.words(colour: look.colours.soft).copyWith(fontFeatures: const [FontFeature.tabularFigures()]);
    return _near(isFar, ConstrainedBox(
      constraints: const BoxConstraints(minHeight: Fonts.line),
      child: Wrap(spacing: Gaps.m, crossAxisAlignment: WrapCrossAlignment.center, children: [
        for (final one in said)
          one.name == ''
              ? Text(valueWords(one.value), style: soft)
              : Text.rich(TextSpan(children: [TextSpan(text: '${one.name} '), TextSpan(text: valueWords(one.value, written), style: clear)]), style: soft),
        // No higher than the words beside it, or the card would grow.
        if (onAll case final onAll?) Passing(child: SizedBox(height: Fonts.line, child: Button('Show all', kind: 'text', isLow: true, onPress: onAll))),
      ]),
    ));
  }
}

class _ChartView extends StatefulWidget {
  const _ChartView({
    required this.chart, required this.now, required this.about, required this.title, required this.ask, required this.isSmall, required this.isFar, required this.above,
    required this.paper,
  });
  final Chart chart;
  final List<Said> now;
  final String about, title;
  final AskRow? ask;
  final bool isSmall, isFar;
  final double above;
  final Paper paper;

  @override
  State<_ChartView> createState() => _ChartViewState();
}

class _ChartViewState extends State<_ChartView> {
  /// The names of those that somebody left out. After a run, they are still left out.
  Set<String> _left = {};
  Set<int> _hidden = {};
  Part? _part;
  Drawing? _drawing;
  double _wide = 0;

  @override
  void initState() {
    super.initState();
    _hidden = hiddenIn(widget.chart, _left);
  }

  @override
  void didUpdateWidget(_ChartView old) {
    super.didUpdateWidget(old);
    if (!identical(old.chart.json, widget.chart.json)) {
      // Of another chart, such as after a run, all shows again.
      _part = null;
      _hidden = hiddenIn(widget.chart, _left);
      _drawing = null;
    }
    if (!identical(old.paper, widget.paper) || old.isSmall != widget.isSmall) _drawing = null;
  }

  Drawing? _drawn(double room) {
    final wide = room.floorToDouble();
    if (wide != _wide) _drawing = null;
    _wide = wide;
    if (wide <= 0) return null;
    final part = _part, chart = widget.chart;
    return _drawing ??= plotOf(part == null ? chart : closerTo(chart, part), widget.paper, wide, widget.isSmall ? _low : _usual, hidden: _hidden);
  }

  void _show(Part? part) => setState(() {
    _part = part == null ? null : within(widget.chart, _part, part);
    _drawing = null;
  });

  void _turn(int index) => setState(() {
    _left = turned(widget.chart, _left, index);
    _hidden = hiddenIn(widget.chart, _left);
    _drawing = null;
  });

  Widget _answering(Drawing? drawing) => switch (drawing) {
    null => const SizedBox(),
    Empty(:final why) => SoftLine(why, isFar: widget.isFar),
    final Plot plot => Align(
      alignment: Alignment.topLeft, heightFactor: 1,
      child: Answering(plot: plot, title: widget.title, ask: widget.ask, isCloser: _part != null, onCloser: widget.isSmall ? null : _show, isFar: widget.isFar),
    ),
  };

  @override
  Widget build(BuildContext context) {
    final _ChartView(:chart, :paper, :now, :isSmall, :isFar) = widget;
    final finish = chart.finish, legend = finish.legend, format = finish.format, written = format == null ? numberWords : numberFormat(format), marks = chart.marks;
    return LayoutBuilder(builder: (context, room) {
      final isRight = legend == 'right';
      var plot = isRight ? _drawing : _drawn(room.maxWidth);
      final shown = plot is Plot ? plot : null;
      final beside = [
        if (hasLegend(chart)) LegendView.of(chart, hidden: _hidden, paper: paper, onTurn: _turn, isBelow: isRight),
        if (legend != 'none') ...[
          for (final mark in marks)
            if (mark.ramp case final ramp?) AmountsView(ramp: ramp, own: finish.amounts, written: written, paper: paper, isOpen: mark.is_ == 'hills'),
          if (marks.any((mark) => mark.is_ == 'swarms')) LowHigh(paper: paper),
          if (marks.any((mark) => mark.is_ == 'field')) QuietLoud(paper: paper),
          if (shown?.key case final key?) KeyLine(key, paper: paper),
        ],
      ];
      final newest = (now.isNotEmpty && _part == null) || shown == null ? now : shown.newest();
      return _Stacked(
        above: widget.above, about: widget.about, says: shown?.says, isFar: isFar,
        parts: [
          WithLegend(
            legend: legend, beside: [for (final one in beside) _near(isFar, one)],
            // Beside its legend, only the layout knows how much room a chart has. What it says goes into the next frame.
            child: !isRight ? _answering(plot) : LayoutBuilder(builder: (context, room) {
              plot = _drawn(room.maxWidth);
              if (!identical(plot, shown)) WidgetsBinding.instance.addPostFrameCallback((_) => mounted ? setState(() {}) : null);
              return _answering(plot);
            }),
          ),
        ],
        below: isSmall || plot is Empty ? null : _NowLine(newest, written, isFar: isFar, onAll: _part == null ? null : () => _show(null)),
      );
    });
  }
}
