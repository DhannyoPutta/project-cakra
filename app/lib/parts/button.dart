// Everything that is pressed: a button with words, or one with only a sign on it.
//
// One question has one `main` button. The others are `plain`, or `text` where they stand among
// words. `isLow` is for tight rows.

import 'dart:math';

import 'package:flutter/widgets.dart';

import '../look/path.dart';
import '../look/theme.dart';
import '../look/wear.dart';
import '../named.dart';
import 'press.dart';

class Button extends StatelessWidget {
  const Button(
    this.words, {
    super.key, required this.onPress, this.kind = 'plain', this.isLow = false, this.isOff = false, this.isWorking = false, this.isOpen, this.isOn,
    this.isFirst = false, this.sign, this.isSolid = false, this.about, this.hint, this.focus, this.isWide = false,
    this.isNamed = false, this.style,
  });

  final String words;

  /// The words have a name in them, as in `Named`.
  final bool isNamed;
  final VoidCallback? onPress;

  /// `main`, `plain` or `text`.
  final String kind;
  final bool isLow, isOff;

  /// What it started is still going on.
  final bool isWorking;
  final bool? isOpen, isOn;
  final bool isFirst;

  /// Stands before the words. One of `Signs`.
  final String? sign;

  /// The sign is filled.
  final bool isSolid;

  /// For screen readers, where the words alone do not say what it is about.
  final String? about;
  final String? hint;
  final FocusNode? focus;

  /// As wide as there is room, and not as its words.
  final bool isWide;

  /// Of its words, if that says what it does, such as bold.
  final TextStyle? style;

  @override
  Widget build(BuildContext context) {
    final isStill = isOff || isWorking, isText = kind == 'text';
    return Press(
      onPress: onPress, isOff: isStill, isOpen: isOpen, isOn: isOn, isFirst: isFirst, hint: hint, focus: focus,
      about: about ?? (isNamed ? words.replaceAll('`', '') : words),
      builder: (context, now) {
        final look = Look.of(context), colours = look.colours, isMain = kind == 'main';
        // Else as the words around it.
        final own = DefaultTextStyle.of(context).style.color ?? colours.text;
        final colour = isStill ? colours.onOff : isMain ? colours.onMain : !isText ? own : now.isOver ? colours.linkHover : colours.medium;
        final back = isText ? null : isStill ? colours.off : isMain ? (now.isOver ? colours.mainHover : colours.main) : now.isOver ? colours.hover
          : colours.card;
        final isOnPlain = kind == 'plain' && (isOn ?? false);
        final line = isStill || kind != 'plain' ? null : isOnPlain ? colours.main : colours.tagEdge;
        return Container(
          height: isLow ? Heights.low : Heights.row, width: isWide ? double.infinity : null,
          padding: EdgeInsets.symmetric(horizontal: isText ? 0 : isLow ? Gaps.s : Gaps.m),
          decoration: BoxDecoration(
            // Over the card, because it can stand on any colour that somebody chose.
            color: isOnPlain ? Color.alphaBlend(colours.target, colours.card) : back,
            border: isText ? null : Border.all(color: line ?? const Color(0x00000000), width: Shapes.line, strokeAlign: BorderSide.strokeAlignInside),
            borderRadius: BorderRadius.circular(Shapes.roundButton),
          ),
          child: Row(
            mainAxisSize: isWide ? MainAxisSize.max : MainAxisSize.min, mainAxisAlignment: MainAxisAlignment.center, spacing: Gaps.s,
            children: [
              if (isWorking) Working(colour: colour) else if (sign case final sign?) Shape(sign, colour: colour, isSolid: isSolid),
              Flexible(
                // What a button says is not copied with the words around it.
                child: SelectionContainer.disabled(child: Text.rich(
                  isNamed ? namedSpan(words) : TextSpan(text: words), maxLines: 1, softWrap: false, overflow: TextOverflow.ellipsis,
                  style: look.words(
                    size: isLow ? Fonts.small : Fonts.calm, line: Fonts.line, colour: colour, weight: isMain && !isStill ? Fonts.strong : Fonts.plain,
                    decoration: isText && now.isOver ? TextDecoration.underline : null,
                  ).merge(style),
                )),
              ),
            ],
          ),
        );
      },
    );
  }
}

/// Only a sign. `words` say what it does and show under the pointer.
class SignButton extends StatelessWidget {
  const SignButton({
    super.key, required this.words, required this.sign, required this.onPress, this.about, this.isLow = false, this.isOff = false, this.isOpen, this.isOn,
    this.isFirst = false, this.focus, this.isBare = false, this.ring = Shapes.focus, this.solid,
  });

  /// How far the ring of the keyboard is from its edge.
  final double ring;

  final String words, sign;

  /// The part of the sign that is filled.
  final String? solid;
  final VoidCallback? onPress;

  /// For screen readers, where the words do not say what it is about.
  final String? about;
  final bool isLow, isOff;
  final bool? isOpen, isOn;
  final bool isFirst;
  final FocusNode? focus;

  /// In a field, where it has nothing behind it while it is off.
  final bool isBare;

  @override
  Widget build(BuildContext context) => Press(
    onPress: onPress, isOff: isOff, isOpen: isOpen, isOn: isOn, isFirst: isFirst, hint: words, about: about ?? words, focus: focus, ring: ring,
    builder: (context, now) {
      final colours = Look.of(context).colours, size = isLow ? Heights.low : Heights.row;
      final isActive = now.isOver || (isOpen ?? false), isPressed = isOn ?? false;
      return Container(
        width: size, height: size, alignment: Alignment.center,
        decoration: BoxDecoration(
          color: isOff ? (isBare ? null : colours.off) : isPressed ? colours.target : isActive ? colours.hover : null,
          borderRadius: BorderRadius.circular(Shapes.roundButton),
        ),
        child: Stack(children: [
          for (final (part, isSolid) in [(sign, false), if (solid case final solid?) (solid, true)])
            Shape(part, isSolid: isSolid, colour: isOff ? colours.onOff : isPressed ? colours.medium : isActive ? colours.text : colours.soft),
        ]),
      );
    },
  );
}

/// Several that belong together, in a row.
class Buttons extends StatelessWidget {
  const Buttons({super.key, required this.children});
  final List<Widget> children;

  @override
  Widget build(BuildContext context) => Wrap(spacing: Gaps.s, runSpacing: Gaps.s, crossAxisAlignment: WrapCrossAlignment.center, children: children);
}

/// One of `Signs`. What it means is always said in words too.
class Shape extends StatelessWidget {
  const Shape(this.sign, {super.key, this.colour, this.size = 16, this.line = Shapes.lineSign, this.isSolid = false});
  final String sign;
  final Color? colour;
  final double size, line;

  /// Filled, for a small one beside a number.
  final bool isSolid;

  @override
  Widget build(BuildContext context) => CustomPaint(
    size: Size.square(size), painter: _ShapePainter(sign, colour ?? DefaultTextStyle.of(context).style.color ?? Look.of(context).colours.text, line, isSolid),
  );
}

class _ShapePainter extends CustomPainter {
  const _ShapePainter(this.sign, this.colour, this.line, this.isSolid);
  final String sign;
  final Color colour;
  final double line;
  final bool isSolid;

  @override
  void paint(Canvas canvas, Size size) => canvas
    ..scale(size.width / 16)
    ..drawPath(
      pathOf(sign),
      Paint()
        ..color = colour
        ..style = isSolid ? PaintingStyle.fill : PaintingStyle.stroke
        ..strokeWidth = line,
    );

  @override
  bool shouldRepaint(_ShapePainter old) => old.sign != sign || old.colour != colour || old.line != line || old.isSolid != isSolid;
}

/// Turns while something is still going on.
class Working extends StatefulWidget {
  const Working({super.key, required this.colour, this.size = 14});
  final Color colour;
  final double size;

  @override
  State<Working> createState() => _WorkingState();
}

class _WorkingState extends State<Working> with SingleTickerProviderStateMixin {
  late final _turn = AnimationController(vsync: this, duration: const Duration(seconds: 1));

  @override
  void didChangeDependencies() {
    super.didChangeDependencies();
    // Whoever wants less movement gets a still one.
    MediaQuery.disableAnimationsOf(context) ? _turn.stop() : _turn.repeat();
  }

  @override
  void dispose() {
    _turn.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) => RepaintBoundary(
    child: RotationTransition(turns: _turn, child: CustomPaint(size: Size.square(widget.size), painter: _WorkingPainter(widget.colour))),
  );
}

class _WorkingPainter extends CustomPainter {
  const _WorkingPainter(this.colour);
  final Color colour;

  @override
  void paint(Canvas canvas, Size size) => canvas.drawArc(
    (Offset.zero & size).deflate(Shapes.lineMark / 2), pi / 4, 1.5 * pi, false,
    Paint()
      ..color = colour
      ..style = PaintingStyle.stroke
      ..strokeWidth = Shapes.lineMark,
  );

  @override
  bool shouldRepaint(_WorkingPainter old) => old.colour != colour;
}
