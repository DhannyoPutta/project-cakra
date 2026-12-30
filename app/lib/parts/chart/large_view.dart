// One large number: what it is, how it changed, how it got there, and how far it is to a goal.

import 'dart:math';

import 'package:flutter/widgets.dart';

import '../../look/theme.dart';
import '../../look/wear.dart';
import 'answering.dart';
import 'figure.dart';
import 'format.dart';
import 'pieces.dart';
import 'plot.dart' show Plot;
import 'trail.dart';
import 'words.dart';

class LargeView extends StatelessWidget {
  const LargeView({super.key, required this.large, required this.about, required this.now, required this.title, this.isFar = false});
  final Large large;
  final String about, title;
  final List<Said> now;

  /// So far away that only the number or its picture can be read.
  final bool isFar;

  @override
  Widget build(BuildContext context) {
    final look = Look.of(context);
    final Large(:value, :change, :line, :goal, :format) = large;
    final written = format == null ? numberWords : numberFormat(format), number = value is num ? value.toDouble() : 0.0;
    const digits = [FontFeature.tabularFigures()];
    final soft = look.words(colour: look.colours.soft), strong = look.words(size: Fonts.look, weight: Fonts.strong).copyWith(fontFeatures: digits);
    final main = goal == null ? valueWords(value, written) : percentWords(number / goal * 100);
    final what = goal == null ? [about, for (final one in now) valueWords(one.value)].where((words) => words != '').join(', ') : ['of ${written(goal)}', about].join(' ').trimRight();
    final isBare = goal == null && line == null;
    // A number without a picture is all there is, so it is larger from far away.
    if (isFar && isBare) {
      return Transform.translate(
        offset: const Offset(0, 12), child: Transform.scale(scale: 1.75, alignment: Alignment.topLeft, child: Text(main, maxLines: 1, softWrap: false, style: strong)),
      );
    }
    Widget hidden(Widget child) => Visibility(visible: !isFar, maintainSize: true, maintainState: true, maintainAnimation: true, child: child);
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch, mainAxisSize: MainAxisSize.min, spacing: Gaps.s,
      children: [
        hidden(Text.rich(TextSpan(children: [TextSpan(text: main, style: strong), if (what != '') TextSpan(text: ' $what')]), style: soft)),
        if (change != null) hidden(Text.rich(TextSpan(children: [
          if (change['is_more'] case final bool isMore) ...[
            WidgetSpan(alignment: PlaceholderAlignment.middle, child: CustomPaint(size: _Arrow.size, painter: _Arrow(look.colours.change, isUp: isMore))),
            TextSpan(text: ' ${valueWords(change['by'] as Object, written)} ${isMore ? 'more' : 'less'} than '),
          ] else
            const TextSpan(text: 'The same as '),
          TextSpan(text: valueWords(change['on'] as Object)),
        ]), style: soft)),
        if (goal != null) _Small(of: large, title: title, isFar: isFar, draw: (wide) => goalOf(number, goal, about == '' ? title : about, wide, written)),
        if (line != null) _Small(of: large, title: title, isFar: isFar, draw: (wide) => trailOf(line, about == '' ? title : about, wide, written)),
      ],
    );
  }
}

/// Up or down. It is drawn, because not every computer has letters with this sign.
class _Arrow extends Pieced {
  _Arrow(this.colour, {required this.isUp});
  final Color colour;
  final bool isUp;

  static const size = Size(10, 9);

  @override
  late final List<Piece> pieces = [PathPiece(isUp ? 'M0 9L5 0L10 9Z' : 'M0 0L5 9L10 0Z', fill: colour)];

  @override
  bool shouldRepaint(_Arrow old) => old.colour != colour || old.isUp != isUp;
}

/// A small picture below the number, as wide as there is room.
class _Small extends StatefulWidget {
  const _Small({required this.of, required this.title, required this.draw, required this.isFar});
  final Large of;
  final String title;
  final Plot? Function(double wide) draw;
  final bool isFar;

  @override
  State<_Small> createState() => _SmallState();
}

class _SmallState extends State<_Small> {
  static const _most = 280.0;
  double _wide = 0;
  Plot? _plot;

  @override
  void didUpdateWidget(_Small old) {
    super.didUpdateWidget(old);
    if (!identical(old.of.json, widget.of.json) || old.title != widget.title) _wide = 0;
  }

  @override
  Widget build(BuildContext context) => LayoutBuilder(builder: (context, room) {
    final wide = min(_most, room.maxWidth).floorToDouble();
    if (wide != _wide) {
      _wide = wide;
      _plot = wide > 0 ? widget.draw(wide) : null;
    }
    final plot = _plot;
    return plot == null ? const SizedBox() : Align(alignment: Alignment.centerLeft, heightFactor: 1, child: Answering(plot: plot, title: widget.title, isFar: widget.isFar));
  });
}
