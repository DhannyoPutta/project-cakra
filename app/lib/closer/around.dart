// What the sides of the stage are made of, the same for all shapes: a line for each group, what is
// known about the picked thing, the strip with all of it, and the question before a lot is read.

import 'dart:math';

import 'package:flutter/gestures.dart';
import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';

import '../hold.dart';
import '../look/theme.dart';
import '../look/wear.dart';
import '../panel/sift.dart' show HeavyRead;
import '../parts/button.dart';
import '../parts/hint.dart';
import '../parts/list.dart' show wideOf;
import '../parts/press.dart';
import '../parts/scrolled.dart';
import '../state.dart' show large;
import 'span.dart';

/// How large a file is, such as `1.2 MB`.
String sizeWords(int bytes) {
  const units = ['bytes', 'kB', 'MB', 'GB', 'TB'];
  if (bytes < 1000) return bytes == 1 ? '1 byte' : '$bytes bytes';
  var size = bytes.toDouble(), unit = 0;
  while (size >= 999.5 && unit < units.length - 1) {
    size /= 1000;
    unit++;
  }
  return '${size < 9.95 ? size.toStringAsFixed(1) : size.round()} ${units[unit]}';
}

/// A name in one line. Where it does not fit it is cut, and all of it shows under the pointer, or two
/// names that differ at their ends would look the same.
class OneLine extends StatelessWidget {
  const OneLine(this.words, {super.key, this.style});
  final String words;
  final TextStyle? style;

  @override
  Widget build(BuildContext context) {
    final whole = DefaultTextStyle.of(context).style.merge(style), line = Text(words, maxLines: 1, softWrap: false, overflow: TextOverflow.ellipsis, style: style);
    return LayoutBuilder(builder: (context, room) => wideOf(words, whole, MediaQuery.textScalerOf(context)) > room.maxWidth ? Hint(words: words, child: line) : line);
  }
}

/// A small title between the parts of a side.
class SideTitle extends StatelessWidget {
  const SideTitle(this.words, {super.key});
  final String words;

  @override
  Widget build(BuildContext context) {
    final look = Look.of(context);
    return Padding(
      padding: const EdgeInsets.only(top: Gaps.m, bottom: Gaps.xs),
      child: Semantics(header: true, child: Text(words, style: look.words(size: Fonts.small, line: Fonts.lineSmall, weight: Fonts.strong, colour: look.colours.soft))),
    );
  }
}

/// One group in the side on the left. A click on it shows only that, or goes there.
class SideRow extends StatelessWidget {
  const SideRow(this.words, {super.key, required this.many, required this.onPress, this.share, this.wrong, this.said, this.below, this.isOn = false, this.isCode = false, this.colour});

  /// What it is called, and how much of it there is.
  final String words, many;

  /// From 0 to 1, how much of all of it this is. The line below has this length, and `wrong` of that
  /// is orange. Both are true to scale, so a small part looks small, and `said` has it in words.
  final double? share, wrong;
  final String? said;

  /// A small drawing of it.
  final Widget? below;
  final bool isOn, isCode;

  /// In front of the words, for what has a colour on the stage.
  final Color? colour;
  final VoidCallback? onPress;

  @override
  Widget build(BuildContext context) {
    final look = Look.of(context), colours = look.colours;
    return Press(
      onPress: onPress, isOn: isOn, round: Shapes.roundItem, ring: -Shapes.focus,
      builder: (context, now) => Container(
        padding: const EdgeInsets.symmetric(horizontal: Gaps.s, vertical: Gaps.xs),
        decoration: BoxDecoration(color: isOn ? colours.picked : now.isOver && onPress != null ? colours.hover : null, borderRadius: BorderRadius.circular(Shapes.roundItem)),
        child: Column(crossAxisAlignment: CrossAxisAlignment.stretch, mainAxisSize: MainAxisSize.min, children: [
          Row(children: [
            if (colour case final colour?) Container(
              width: Gaps.s, height: Gaps.s, margin: const EdgeInsets.only(right: Gaps.s),
              decoration: BoxDecoration(color: colour, borderRadius: BorderRadius.circular(Shapes.roundBar)),
            ),
            Expanded(child: OneLine(words, style: look.words(size: Fonts.calm, line: Fonts.line, isCode: isCode))),
            const SizedBox(width: Gaps.s),
            Text(many, maxLines: 1, style: look.words(size: Fonts.small, line: Fonts.line, colour: colours.soft)),
          ]),
          if (share case final share?) Padding(
            padding: const EdgeInsets.symmetric(vertical: 3),
            child: CustomPaint(size: const Size(double.infinity, 4), painter: _SharePainter(share, wrong ?? 0, back: colours.track, main: colours.seriesBlue, wrongIn: colours.seriesOrange)),
          ),
          ?below,
          if (said case final said?) OneLine(said, style: look.words(size: Fonts.small, line: Fonts.lineSmall, colour: colours.soft)),
        ]),
      ),
    );
  }
}

class _SharePainter extends CustomPainter {
  const _SharePainter(this.share, this.wrong, {required this.back, required this.main, required this.wrongIn});
  final double share, wrong;
  final Color back, main, wrongIn;

  @override
  void paint(Canvas canvas, Size size) {
    void bar(double wide, Color colour) => wide <= 0 ? null : canvas.drawRRect(
      RRect.fromRectAndRadius(Rect.fromLTWH(0, 0, max(1, wide), size.height), const Radius.circular(Shapes.roundBar)), Paint()..color = colour);
    final own = size.width * share.clamp(0, 1);
    bar(size.width, back);
    bar(own, main);
    bar(own * wrong.clamp(0, 1), wrongIn);
  }

  @override
  bool shouldRepaint(_SharePainter old) => (old.share, old.wrong, old.back, old.main) != (share, wrong, back, main);
}

/// What a colour on the stage or in the strip means.
class Means extends StatelessWidget {
  const Means(this.colour, this.words, {super.key});
  final Color colour;
  final String words;

  @override
  Widget build(BuildContext context) {
    final look = Look.of(context);
    return Row(mainAxisSize: MainAxisSize.min, spacing: Gaps.xs + 1, children: [
      SizedBox.square(dimension: Gaps.s, child: DecoratedBox(decoration: BoxDecoration(color: colour, borderRadius: BorderRadius.circular(Shapes.roundBar)))),
      Text(words, maxLines: 1, style: look.words(size: Fonts.small, line: Fonts.lineSmall, colour: look.colours.soft)),
    ]);
  }
}

/// What is known about the picked thing: names on the left, and what each is on the right.
class Facts extends StatelessWidget {
  const Facts(this.all, {super.key});

  /// `tone` is one of `Look.tone`, for what has to be noticed. The words say it too.
  final List<({String name, String words, String? tone})> all;

  static ({String name, String words, String? tone}) one(String name, String words, [String? tone]) => (name: name, words: words, tone: tone);

  @override
  Widget build(BuildContext context) {
    final look = Look.of(context);
    return Column(crossAxisAlignment: CrossAxisAlignment.stretch, mainAxisSize: MainAxisSize.min, children: [
      for (final (:name, :words, :tone) in all) Padding(
        padding: const EdgeInsets.symmetric(vertical: 2),
        child: MergeSemantics(child: Row(crossAxisAlignment: CrossAxisAlignment.start, spacing: Gaps.s, children: [
          Expanded(flex: 2, child: Text(name, style: look.words(size: Fonts.calm, line: Fonts.line, colour: look.colours.soft))),
          Expanded(flex: 3, child: Text(words, style: look.words(size: Fonts.calm, line: Fonts.line, colour: tone == null ? null : look.tone(tone)))),
        ])),
      ),
    ]);
  }
}

/// Before all of something large is read: how heavy that is, and the button that says yes. `does`
/// is what one gets for it, as on a button, such as `Count all lines`.
class MayRead extends StatelessWidget {
  const MayRead({super.key, required this.asks, required this.does, required this.onYes});
  final HeavyRead asks;
  final String does;
  final VoidCallback onYes;

  @override
  Widget build(BuildContext context) {
    final look = Look.of(context), style = look.words(size: Fonts.calm, line: Fonts.line);
    return Semantics(liveRegion: true, child: Wrap(spacing: Gaps.m, runSpacing: Gaps.s, crossAxisAlignment: WrapCrossAlignment.center, children: [
      Text.rich(TextSpan(style: style, children: [
        const TextSpan(text: 'That reads all of it: '),
        TextSpan(text: large(asks.words), style: TextStyle(color: look.tone(asks.grade))),
        TextSpan(text: ', ${asks.work}.'),
      ])),
      Button(does, isLow: true, onPress: onYes),
    ]));
  }
}

/// All of something long in one line, with a box around what shows. The box can be dragged, a click
/// goes there, and so do the arrow keys.
class Ribbon extends StatefulWidget {
  const Ribbon({super.key, required this.span, required this.paint, required this.about, this.repaint, this.said});
  final Span span;

  /// Draws all of it into this size, in the look of now.
  final void Function(Canvas canvas, Size size, Look look) paint;

  /// For what changes besides the look and the widget itself.
  final Listenable? repaint;

  /// What a screen reader calls it, and what it says about where the box is.
  final String about;
  final String Function(Span span)? said;

  @override
  State<Ribbon> createState() => _RibbonState();
}

class _RibbonState extends State<Ribbon> {
  final _hold = Hold(), _focus = FocusNode();
  bool _isRinged = false;

  @override
  void dispose() {
    _hold.dispose();
    _focus.dispose();
    super.dispose();
  }

  void _take(PointerDownEvent event, double wide) {
    final span = widget.span, all = span.all;
    if (all <= 0 || wide <= 0) return;
    final place = event.localPosition.dx / wide * all;
    // Whoever takes the box moves it. Beside it, its middle jumps there first.
    if (place < span.from || place > span.to) span.show(place - span.long / 2, place + span.long / 2);
    final first = place - span.from;
    _focus.requestFocus();
    _hold.begin(event, move: (move) {
      final now = event.localPosition.dx + move.position.dx - event.position.dx, from = now / wide * all - first;
      span.show(from, from + span.long);
    });
  }

  KeyEventResult _onKey(FocusNode _, KeyEvent event) {
    if (event is KeyUpEvent) return KeyEventResult.ignored;
    final span = widget.span, step = span.long * (HardwareKeyboard.instance.isShiftPressed ? 1 : 0.2);
    switch (event.logicalKey) {
      case LogicalKeyboardKey.arrowLeft: span.move(-step);
      case LogicalKeyboardKey.arrowRight: span.move(step);
      case LogicalKeyboardKey.home: span.move(-span.all);
      case LogicalKeyboardKey.end: span.move(span.all);
      default: return KeyEventResult.ignored;
    }
    return KeyEventResult.handled;
  }

  void _onSignal(PointerSignalEvent event, double wide) {
    if (event is! PointerScrollEvent) return;
    GestureBinding.instance.pointerSignalResolver.register(event, (_) {
      final far = event.scrollDelta.dx.abs() > event.scrollDelta.dy.abs() ? event.scrollDelta.dx : event.scrollDelta.dy;
      widget.span.move(far / 100 * widget.span.long * 0.2);
    });
  }

  @override
  Widget build(BuildContext context) {
    final look = Look.of(context), span = widget.span;
    return LayoutBuilder(builder: (context, room) => ListenableBuilder(listenable: span, builder: (context, child) => Semantics(
      container: true, slider: true, label: widget.about, value: widget.said?.call(span) ?? '${(span.from / max(1e-9, span.all) * 100).round()}%',
      increasedValue: 'further right', decreasedValue: 'further left', onIncrease: () => span.move(span.long * 0.2), onDecrease: () => span.move(-span.long * 0.2),
      child: child,
    ), child: Focus(
      focusNode: _focus, onKeyEvent: _onKey, onFocusChange: (has) => setState(() => _isRinged = has && HardwareKeyboard.instance.logicalKeysPressed.isNotEmpty),
      child: Listener(
        behavior: HitTestBehavior.opaque, onPointerDown: (event) => _take(event, room.maxWidth), onPointerSignal: (event) => _onSignal(event, room.maxWidth),
        child: MouseRegion(cursor: SystemMouseCursors.click, child: CustomPaint(
          foregroundPainter: _BoxPainter(span, look, isRinged: _isRinged),
          child: RepaintBoundary(child: CustomPaint(size: Size.infinite, painter: _AllPainter(widget.paint, look, widget.repaint))),
        )),
      ),
    )));
  }
}

class _AllPainter extends CustomPainter {
  _AllPainter(this.draw, this.look, Listenable? repaint) : super(repaint: repaint);
  final void Function(Canvas canvas, Size size, Look look) draw;
  final Look look;

  @override
  void paint(Canvas canvas, Size size) {
    canvas.clipRect(Offset.zero & size);
    draw(canvas, size, look);
  }

  @override
  bool shouldRepaint(_AllPainter old) => old.draw != draw || old.look != look;
}

class _BoxPainter extends CustomPainter {
  _BoxPainter(this.span, this.look, {required this.isRinged}) : super(repaint: span);
  final Span span;
  final Look look;
  final bool isRinged;

  @override
  void paint(Canvas canvas, Size size) {
    if (span.all <= 0) return;
    // Of something very long, the box would be too thin to see.
    var from = span.from / span.all * size.width, to = span.to / span.all * size.width;
    if (to - from < 6) (from, to) = ((from + to) / 2 - 3, (from + to) / 2 + 3);
    final box = Rect.fromLTRB(max(0, from), 0, min(size.width, to), size.height), dim = Paint()..color = look.colours.panel.withValues(alpha: 0.55);
    canvas
      ..drawRect(Rect.fromLTRB(0, 0, box.left, size.height), dim)
      ..drawRect(Rect.fromLTRB(box.right, 0, size.width, size.height), dim)
      ..drawRRect(RRect.fromRectAndRadius(box.deflate(0.75), const Radius.circular(Shapes.roundWell)), Paint()
        ..color = look.colours.main
        ..style = PaintingStyle.stroke
        ..strokeWidth = isRinged ? Shapes.focus + 1 : 1.5);
  }

  @override
  bool shouldRepaint(_BoxPainter old) => old.span != span || old.look != look || old.isRinged != isRinged;
}

/// A side that has only some words.
Widget sideOf(List<Widget> children, {String? about}) => Scrolled.one(
  about: about, isText: true, Column(crossAxisAlignment: CrossAxisAlignment.stretch, mainAxisSize: MainAxisSize.min, children: children));
