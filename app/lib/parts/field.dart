// Everything that is typed into. A field is as high as a button, so both stand in one row.

import 'dart:math';

import 'package:flutter/gestures.dart';
import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';

import '../look/theme.dart';
import '../look/wear.dart';
import 'above.dart';
import 'button.dart';
import 'frame.dart';
import 'list.dart';
import 'marking.dart';
import 'pick.dart';
import 'typing.dart';

/// So wide is a field if nobody says something else.
const _wide = 180.0;

class TextField extends StatefulWidget {
  const TextField({
    super.key, required this.words, required this.value, required this.onType, this.isNamed = false, this.hint, this.wrong, this.isWrong = false,
    this.isOff = false,
    this.isFirst = false, this.isLow = false, this.unit, this.width, this.isCode = false, this.isSearch = false, this.onEnter, this.onEscape, this.onKey,
    this.onLeave,
    this.letters, this.most, this.make, this.isPicked = false, this.offers, this.focus,
  });

  /// What belongs into it.
  final String words;
  final String value;
  final ValueChanged<String> onType;

  /// Shows the words above it. Otherwise something beside it says them already.
  final bool isNamed;

  /// In the empty field.
  final String? hint;

  /// Why what is in it cannot be used, as a whole sentence. `isWrong` alone is for where something
  /// else says why.
  final String? wrong;
  final bool isWrong, isOff, isFirst, isLow;

  /// Stands behind what is typed, such as `minutes`.
  final String? unit;

  /// Without it 180, and never wider than there is room. `double.infinity` takes all of that.
  final double? width;

  /// A name or a piece of code.
  final bool isCode;

  /// Has the sign for it, and Escape empties it.
  final bool isSearch;

  /// Both only hear the key. Escape goes on to what the field stands in.
  final VoidCallback? onEnter, onEscape;
  final KeyEventResult Function(KeyEvent event)? onKey;

  /// Somebody goes somewhere else.
  final VoidCallback? onLeave;

  /// As wide as so many letters.
  final int? letters;
  final int? most;

  /// Makes something else of the text while it is typed.
  final String Function(String text)? make;

  /// Whoever comes here can type over what is there.
  final bool isPicked;

  /// What it suggests while one types.
  final List<String>? offers;
  final FocusNode? focus;

  @override
  State<TextField> createState() => _TextFieldState();
}

class _TextFieldState extends State<TextField> {
  FocusNode? _own;
  FocusNode get _focus => widget.focus ?? (_own ??= FocusNode());

  /// The offers show, and the keys are on this one.
  bool _isOffering = false;
  int _at = -1;

  @override
  void dispose() {
    _own?.dispose();
    super.dispose();
  }

  List<Choice> get _offers {
    final typed = widget.value.toLowerCase();
    return [for (final one in widget.offers ?? const <String>[]) if (one.toLowerCase().contains(typed) && one != widget.value) Choice(one)];
  }

  void _offer(bool isOffering) {
    if (!mounted || (widget.offers == null && !_isOffering)) return;
    setState(() {
      _isOffering = isOffering;
      _at = -1;
    });
  }

  void _take(int line) {
    final one = _offers[line].value;
    _offer(false);
    widget.onType(one);
  }

  KeyEventResult _onKey(KeyEvent event) {
    final key = event.logicalKey, isEnter = key == LogicalKeyboardKey.enter || key == LogicalKeyboardKey.numpadEnter,
      isEscape = key == LogicalKeyboardKey.escape;
    if (widget.offers != null) {
      final offers = _offers, isOpen = _isOffering && offers.isNotEmpty;
      if (key == LogicalKeyboardKey.arrowDown || (key == LogicalKeyboardKey.arrowUp && isOpen)) {
        if (offers.isEmpty) return KeyEventResult.ignored;
        setState(() {
          _at = isOpen ? nextLine(key, _at, offers.length)! : 0;
          _isOffering = true;
        });
        return KeyEventResult.handled;
      }
      if (isOpen && isEnter && _at >= 0) {
        _take(_at);
        return KeyEventResult.handled;
      }
      if (isOpen && isEscape) {
        _offer(false);
        return KeyEventResult.handled;
      }
    }
    if (widget.onKey?.call(event) == KeyEventResult.handled) return KeyEventResult.handled;
    if (event is! KeyDownEvent) return KeyEventResult.ignored;
    if (isEnter) widget.onEnter?.call();
    if (isEscape) {
      if (widget.isSearch && widget.value.isNotEmpty) {
        widget.onType('');
        return KeyEventResult.handled;
      }
      widget.onEscape?.call();
    }
    return KeyEventResult.ignored;
  }

  @override
  Widget build(BuildContext context) {
    final TextField(:words, :value, :hint, :isCode, :isLow, :isOff, :isSearch, :letters, :unit, :wrong, :width) = widget;
    final look = Look.of(context), style = look.words(size: isLow ? Fonts.small : Fonts.calm, line: Fonts.line, isCode: isCode);
    // One letter more, for the cursor and what is typed next.
    final fitted = letters == null ? null : wideOf('0' * (letters + 1), style, MediaQuery.textScalerOf(context)) + 2 * (Gaps.s + Shapes.line);
    final offers = _isOffering ? _offers : const <Choice>[];
    return Above(
      isOpen: offers.isNotEmpty, opener: _focus, onAway: () => _offer(false), place: _Below.new,
      above: (_) => TextFieldTapRegion(child: Lined(
        all: offers, at: _at, chosen: -1, isCode: isCode, opener: _focus, onPoint: (line) => setState(() => _at = line), onTake: _take,
      )),
      child: Around(
        words: words, isNamed: widget.isNamed, wrong: wrong, isWrong: widget.isWrong, isOff: isOff, isLow: isLow, width: width ?? fitted ?? _wide,
        focus: _focus,
        before: isSearch ? Shape(Signs.search, colour: look.colours.soft) : null, unit: unit,
        child: Typing(
          words: words, value: value, style: style, hint: hint, why: wrong, isWrong: widget.isWrong || wrong != null, isOff: isOff, isFirst: widget.isFirst,
          isPicked: widget.isPicked, most: widget.most, make: widget.make, focus: _focus, onKey: _onKey,
          onLeave: () {
            _offer(false);
            widget.onLeave?.call();
          },
          onType: (text) {
            _offer(true);
            widget.onType(text);
          },
        ),
      ),
    );
  }
}

class _Below extends SingleChildLayoutDelegate {
  _Below(Rect opener) : _around = opener.inflate(Gaps.xs);

  /// The edge of the field is around what one types into.
  final Rect _around;

  @override
  BoxConstraints getConstraintsForChild(BoxConstraints room) => BoxConstraints(maxWidth: room.maxWidth, maxHeight: roomBeside(_around, room.biggest));

  @override
  Offset getPositionForChild(Size room, Size own) {
    final (:left, :top, most: _) = putBeside(_around.translate(-Gaps.xs - Shapes.line, 0), own, room);
    return Offset(left, top);
  }

  @override
  bool shouldRelayout(_Below old) => true;
}

/// As short as it can be: `14` and not `14.0`.
String numberWords(num value) => value is double && value == value.roundToDouble() && value.abs() < 1e15 ? '${value.toInt()}' : '$value';

/// The number in a text, or nothing if there is none or only half of one, such as a minus.
num? numberIn(String text) {
  final typed = text.trim();
  if (!RegExp(r'^-?(\d+\.?\d*|\.\d+)(e[-+]?\d+)?$', caseSensitive: false).hasMatch(typed)) return null;
  final number = double.parse(typed);
  return number.isFinite ? _plain(number) : null;
}

/// A whole number as an `int`, and without the dust of adding steps such as 0.1.
num _plain(num value) {
  final clean = value is int ? value : double.parse(value.toStringAsPrecision(12));
  return clean == clean.roundToDouble() && clean.abs() < 1e15 ? clean.toInt() : clean;
}

/// Always gives a number from `from` to `to`. While somebody types, it can be empty.
class NumberField extends StatefulWidget {
  const NumberField({
    super.key, required this.words, required this.value, required this.onType, this.onEmpty, this.hint, this.from, this.to, this.step = 1, this.isNamed = false,
    this.wrong, this.isWrong = false, this.isOff = false, this.isFirst = false, this.isLow = false, this.unit, this.width, this.focus,
  });

  final String words;

  /// Nothing only if there is an `onEmpty`.
  final num? value;
  final ValueChanged<num> onType;

  /// It can stay empty.
  final VoidCallback? onEmpty;
  final String? hint;
  final num? from, to;
  final num step;
  final bool isNamed;
  final String? wrong;
  final bool isWrong, isOff, isFirst, isLow;
  final String? unit;
  final double? width;
  final FocusNode? focus;

  @override
  State<NumberField> createState() => _NumberFieldState();
}

class _NumberFieldState extends State<NumberField> {
  FocusNode? _own;
  FocusNode get _focus => widget.focus ?? (_own ??= FocusNode());
  String? _typed;

  @override
  void dispose() {
    _own?.dispose();
    super.dispose();
  }

  void _type(String? text) {
    if (mounted) setState(() => _typed = text);
  }

  num _within(num next) => max(widget.from ?? double.negativeInfinity, min(widget.to ?? double.infinity, next));
  void _give(num next) => widget.onType(_plain(_within(next)));

  void _turn(num by) {
    // `value` may not know the last letters yet.
    final typed = numberIn(_typed ?? ''), value = typed == null ? widget.value : _within(typed);
    _type(null);
    // The first press shows where it begins.
    _give(value == null ? widget.from ?? 0 : value + by);
  }

  KeyEventResult _onKey(KeyEvent event) {
    final by = event.logicalKey == LogicalKeyboardKey.arrowUp ? 1 : event.logicalKey == LogicalKeyboardKey.arrowDown ? -1 : 0;
    if (by == 0) return KeyEventResult.ignored;
    _turn(by * widget.step);
    return KeyEventResult.handled;
  }

  @override
  Widget build(BuildContext context) {
    final NumberField(:words, :value, :from, :to, :step, :isOff, :isLow, :wrong) = widget;
    return Around(
      words: words, isNamed: widget.isNamed, wrong: wrong, isWrong: widget.isWrong, isOff: isOff, isLow: isLow, unit: widget.unit,
      width: widget.width ?? _wide, focus: _focus,
      after: isOff ? null : _Turns(
        words: words, onLess: value != null && from != null && value <= from ? null : () => _turn(-step),
        onMore: value != null && to != null && value >= to ? null : () => _turn(step),
      ),
      child: Typing(
        words: words, value: _typed ?? (value == null ? '' : numberWords(value)), hint: widget.hint, why: wrong, isWrong: widget.isWrong || wrong != null,
        isOff: isOff,
        isFirst: widget.isFirst, focus: _focus, only: RegExp(r'[-+0-9.eE]'), onKey: _onKey, onLeave: () => _type(null),
        style: Look.of(context).words(size: isLow ? Fonts.small : Fonts.calm, line: Fonts.line),
        onType: (text) {
          _type(text);
          if (numberIn(text) case final number?) {
            _give(number);
          } else if (text.isEmpty) {
            // Half a number, such as only a minus, is not empty.
            widget.onEmpty?.call();
          }
        },
      ),
    );
  }
}

/// Less and more, at the end of a field.
class _Turns extends StatelessWidget {
  const _Turns({required this.words, required this.onLess, required this.onMore});
  final String words;

  /// Without one, there is nothing beyond.
  final VoidCallback? onLess, onMore;

  @override
  Widget build(BuildContext context) => SizedBox(
    // They lie a little over each other and over the room beside them, because their signs are small.
    width: 2 * Heights.low - 2 * Gaps.xs, height: Heights.low,
    child: Stack(clipBehavior: Clip.none, children: [
      for (final (left, name, sign, onPress) in [(0.0, 'Less', Signs.less, onLess), (Heights.low - Gaps.xs, 'More', Signs.greater, onMore)])
        Positioned(left: left, child: SignButton(words: '$name: $words', sign: sign, isLow: true, isBare: true, isOff: onPress == null, onPress: onPress)),
    ]),
  );
}

/// For several lines. Its lower edge can be pulled.
class LongField extends StatefulWidget {
  const LongField({
    super.key, required this.words, required this.value, required this.onType, this.hint, this.rows = 3, this.isNamed = false, this.wrong, this.isWrong = false,
    this.isOff = false, this.isFirst = false, this.width, this.focus,
  });

  final String words, value;
  final ValueChanged<String> onType;
  final String? hint;
  final int rows;
  final bool isNamed;
  final String? wrong;
  final bool isWrong, isOff, isFirst;
  final double? width;
  final FocusNode? focus;

  @override
  State<LongField> createState() => _LongFieldState();
}

class _LongFieldState extends State<LongField> {
  static const _least = Fonts.line + 2 * Gaps.xs + 2 * Shapes.line;
  FocusNode? _own;
  FocusNode get _focus => widget.focus ?? (_own ??= FocusNode());
  double? _high;

  @override
  void dispose() {
    _own?.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final LongField(:words, :rows, :isOff, :wrong) = widget;
    final look = Look.of(context), high = _high ?? rows * Fonts.line + _least - Fonts.line;
    return Around(
      words: words, isNamed: widget.isNamed, wrong: wrong, isWrong: widget.isWrong, isOff: isOff, isLong: true, width: widget.width ?? _wide, focus: _focus,
      child: SizedBox(height: high - 2 * Shapes.line, child: Stack(children: [
        Positioned.fill(child: Padding(
          padding: const EdgeInsets.symmetric(horizontal: Gaps.s, vertical: Gaps.xs),
          child: Typing(
            words: words, value: widget.value, onType: widget.onType, hint: widget.hint, why: wrong, isWrong: widget.isWrong || wrong != null, isOff: isOff,
            isFirst: widget.isFirst, focus: _focus, rows: rows, style: look.words(size: Fonts.calm, line: Fonts.line),
          ),
        )),
        Positioned(right: 0, bottom: 0, child: MouseRegion(
          cursor: SystemMouseCursors.resizeUpDown,
          child: GestureDetector(
            behavior: HitTestBehavior.opaque, excludeFromSemantics: true, dragStartBehavior: DragStartBehavior.down,
            onVerticalDragUpdate: (move) => setState(() => _high = max(_least, (_high ?? high) + move.delta.dy)),
            child: CustomPaint(size: const Size.square(12), painter: _PullPainter(look.colours.soft)),
          ),
        )),
      ])),
    );
  }
}

class _PullPainter extends CustomPainter {
  const _PullPainter(this.colour);
  final Color colour;

  @override
  void paint(Canvas canvas, Size size) {
    final paint = Paint()
      ..color = colour
      ..strokeWidth = Shapes.line;
    for (final far in [4.0, 8.0]) {
      canvas.drawLine(Offset(size.width - 2 - far, size.height - 2), Offset(size.width - 2, size.height - 2 - far), paint);
    }
  }

  @override
  bool shouldRepaint(_PullPainter old) => old.colour != colour;
}

/// What each kind has around it: its name above, the edge, and below why something is wrong.
class Around extends StatefulWidget {
  const Around({
    super.key, required this.words, required this.child, required this.focus, required this.width, this.isNamed = false, this.wrong, this.isWrong = false,
    this.isOff = false, this.isLow = false, this.isLong = false, this.unit, this.before, this.after,
  });

  final String words;
  final Widget child;
  final FocusNode focus;
  final double width;
  final bool isNamed, isWrong, isOff, isLow, isLong;
  final String? wrong, unit;
  final Widget? before, after;

  @override
  State<Around> createState() => _AroundState();
}

class _AroundState extends State<Around> {
  @override
  void initState() {
    super.initState();
    widget.focus.addListener(_onFocus);
  }

  @override
  void didUpdateWidget(Around old) {
    super.didUpdateWidget(old);
    if (old.focus == widget.focus) return;
    old.focus.removeListener(_onFocus);
    widget.focus.addListener(_onFocus);
  }

  @override
  void dispose() {
    widget.focus.removeListener(_onFocus);
    super.dispose();
  }

  void _onFocus() {
    if (mounted) setState(() {});
  }

  @override
  Widget build(BuildContext context) {
    final Around(:words, :child, :focus, :isNamed, :isWrong, :isOff, :isLow, :isLong, :wrong, :unit, :before, :after) = widget;
    final look = Look.of(context), colours = look.colours;
    final frame = Frame(
      isLow: isLow, isOff: isOff, isWrong: isWrong || wrong != null, isActive: focus.hasFocus && !isOff, isLong: isLong, width: double.infinity,
      child: isLong ? child : Row(spacing: Gaps.s, children: [
        ?before,
        Expanded(child: child),
        if (unit != null) Text(unit, maxLines: 1, style: look.words(size: isLow ? Fonts.small : Fonts.calm, line: Fonts.line, colour: colours.soft)),
        ?after,
      ]),
    );
    // Beside the letters one is in the field too.
    final box = isOff ? frame : OwnHands(child: MouseRegion(
      cursor: SystemMouseCursors.text,
      child: TextFieldTapRegion(child: GestureDetector(behavior: HitTestBehavior.opaque, excludeFromSemantics: true, onTap: focus.requestFocus, child: frame)),
    ));
    if (!isNamed && wrong == null) return SizedBox(width: widget.width, child: box);
    return SizedBox(width: widget.width, child: Column(
      crossAxisAlignment: CrossAxisAlignment.start, mainAxisSize: MainAxisSize.min, spacing: Gaps.xs,
      children: [
        if (isNamed) ExcludeSemantics(child: GestureDetector(
          onTap: isOff ? null : focus.requestFocus, child: Text(words, style: look.words(size: Fonts.calm, line: Fonts.line)),
        )),
        box,
        if (wrong != null) Semantics(liveRegion: true, child: Text(wrong, style: look.words(size: Fonts.small, line: Fonts.lineSmall, colour: colours.wrong))),
      ],
    ));
  }
}
