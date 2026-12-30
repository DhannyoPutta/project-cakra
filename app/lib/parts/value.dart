// One value of a step with what changes it: arrows and a field for a number, a list for a choice,
// a box to tick for yes and no.
//
// Without `turn` it is a drawing that takes no clicks. The drawing and the real one have the same
// sizes, so that nothing moves when one takes the place of the other.

import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';

import '../knobs/knobs.dart';
import '../look/theme.dart';
import '../look/wear.dart';
import '../state.dart';
import 'button.dart';
import 'hint.dart';
import 'list.dart';
import 'press.dart';
import 'typing.dart';

const _inner = 26.0, _sign = 11.0;

/// The name of a value and what it is.
class KnobLine extends StatelessWidget {
  const KnobLine({super.key, required this.knob, required this.width, this.turn});
  final Knob knob;

  /// How wide the part with the value is.
  final double width;

  /// Gives it another value, or without one, what its code says. Without `turn`, this is only a
  /// drawing, and whoever shows it draws the signs.
  final ValueChanged<String?>? turn;

  @override
  Widget build(BuildContext context) {
    final line = _Edge(isChanged: knob.isSet, isActive: turn != null, padding: const EdgeInsets.only(left: 9, right: 1), child: Row(spacing: 6, children: [
      Expanded(child: Text(knob.name, maxLines: 1, softWrap: false, overflow: TextOverflow.ellipsis)),
      _Own(knob: knob, width: width, turn: turn),
    ]));
    return turn == null ? line : Hint(words: hintOf(knob), child: line);
  }
}

/// The same without the name, in a line that says it already.
class Value extends StatelessWidget {
  const Value({super.key, required this.knob, required this.width, this.turn});
  final Knob knob;
  final double width;
  final ValueChanged<String?>? turn;

  @override
  Widget build(BuildContext context) => _Edge(
    isChanged: knob.isSet, isActive: turn != null, padding: const EdgeInsets.symmetric(horizontal: 1), child: _Own(knob: knob, width: width, turn: turn),
  );
}

class _Edge extends StatefulWidget {
  const _Edge({required this.isChanged, required this.isActive, required this.padding, required this.child});

  /// Somebody chose it. The rest is from the code.
  final bool isChanged;
  final bool isActive;
  final EdgeInsets padding;
  final Widget child;

  @override
  State<_Edge> createState() => _EdgeState();
}

class _EdgeState extends State<_Edge> {
  bool _hasFocus = false;

  @override
  Widget build(BuildContext context) {
    final look = Look.of(context), colours = look.colours;
    final box = Container(
      height: Heights.row, padding: widget.padding,
      decoration: BoxDecoration(
        color: colours.well, border: Border.all(color: _hasFocus ? colours.main : colours.edge, width: Shapes.line),
        borderRadius: BorderRadius.circular(Shapes.round),
      ),
      child: DefaultTextStyle(style: look.words(size: Fonts.point, line: 20, isCode: true, colour: widget.isChanged ? colours.text : colours.soft),
        child: widget.child),
    );
    if (!widget.isActive) return box;
    return Focus(canRequestFocus: false, skipTraversal: true, onFocusChange: (hasFocus) => setState(() => _hasFocus = hasFocus), child: box);
  }
}

/// Only the part with the value.
class _Own extends StatelessWidget {
  const _Own({required this.knob, required this.width, required this.turn});
  final Knob knob;
  final double width;
  final ValueChanged<String?>? turn;

  @override
  Widget build(BuildContext context) => SizedBox(width: width, height: _inner, child: _what(context));

  Widget _what(BuildContext context) {
    final Knob(:name, :takes, :value, :usual, :options, :canGoBack) = knob;
    final turn = this.turn, words = 'Value of $name';
    switch (takes) {
      case 'whole' || 'number':
        return Row(children: [
          _Arrow(words: 'Less $name', sign: Signs.less, onPress: turn == null ? null : () => turn(stepped(knob, -1))),
          Expanded(child: _Field(knob: knob, words: words, turn: turn)),
          _Arrow(words: 'More $name', sign: Signs.greater, onPress: turn == null ? null : () => turn(stepped(knob, 1))),
        ]);
      case 'switch':
        return _Yes(words: words, value: value, turn: turn);
      case 'one_of':
        if (turn == null) {
          return Padding(padding: const EdgeInsets.only(left: Gaps.xs, right: 22), child: Align(
            alignment: Alignment.centerRight, child: Text(value ?? noValue, maxLines: 1, softWrap: false, overflow: TextOverflow.ellipsis),
          ));
        }
        // Only the code knows what `noValue` is. The others have a sign in front, so that none of
        // them can be the same as this one.
        return PickList(
          kind: 'bare', isCode: true, words: words, value: value == null ? '' : '=$value',
          all: [if (canGoBack && (value == null || usual == null)) const Choice('', words: noValue),
            for (final one in options ?? const <String>[]) Choice('=$one', words: one)],
          // What stands there can be nothing that one could choose.
          hint: value ?? noValue, onPick: (one) => turn(one.isEmpty ? null : one.substring(1)),
        );
      default:
        return _Field(knob: knob, words: words, turn: turn);
    }
  }
}

class _Arrow extends StatelessWidget {
  const _Arrow({required this.words, required this.sign, required this.onPress});
  final String words, sign;
  final VoidCallback? onPress;

  @override
  Widget build(BuildContext context) {
    if (onPress == null) return const SizedBox(width: 22, height: _inner);
    return Press(about: words, onPress: onPress, round: Shapes.roundWell, builder: (context, now) {
      final colours = Look.of(context).colours;
      return Container(
        width: 22, height: _inner, alignment: Alignment.center,
        decoration: BoxDecoration(color: now.isOver ? colours.hover : null, borderRadius: BorderRadius.circular(Shapes.roundWell)),
        child: Shape(sign, size: _sign, isSolid: true, colour: now.isOver ? colours.text : colours.soft),
      );
    });
  }
}

class _Yes extends StatelessWidget {
  const _Yes({required this.words, required this.value, required this.turn});
  final String words;
  final String? value;
  final ValueChanged<String?>? turn;

  Widget _face(BuildContext context, bool isFocused) {
    final colours = Look.of(context).colours, isOn = value == 'true';
    return Padding(padding: const EdgeInsets.only(right: 6), child: Row(mainAxisAlignment: MainAxisAlignment.end, spacing: 8, children: [
      Flexible(child: Text(value == null ? noValue : wordOf(value), maxLines: 1, softWrap: false, overflow: TextOverflow.ellipsis)),
      CustomPaint(
        foregroundPainter: isFocused ? RingPainter(colours.main, round: Shapes.roundWell) : null,
        child: Container(
          width: 15, height: 15, alignment: Alignment.center,
          decoration: BoxDecoration(
            color: isOn ? colours.main : colours.card, border: Border.all(color: isOn ? colours.main : colours.tagEdge, width: Shapes.line),
            borderRadius: BorderRadius.circular(Shapes.roundWell),
          ),
          child: isOn && turn != null ? Shape(Signs.tick, size: _sign, colour: colours.onMain) : null,
        ),
      ),
    ]));
  }

  @override
  Widget build(BuildContext context) => turn == null ? _face(context, false) : Press(
    about: words, kind: 'tick', isOn: value == 'true', ring: null, onPress: () => turn!('${value != 'true'}'),
    builder: (context, now) => _face(context, now.isFocused),
  );
}

/// What is typed counts with Enter, or when one goes somewhere else.
class _Field extends StatefulWidget {
  const _Field({required this.knob, required this.words, required this.turn});
  final Knob knob;
  final String words;
  final ValueChanged<String?>? turn;

  @override
  State<_Field> createState() => _FieldState();
}

class _FieldState extends State<_Field> {
  final _typing = GlobalKey<TypingState>(), _focus = FocusNode();
  String? _typed;

  @override
  void dispose() {
    _focus.dispose();
    super.dispose();
  }

  void _set(String? text) {
    if (mounted) setState(() => _typed = text);
  }

  void _commit() {
    final text = _typed, knob = widget.knob, turn = widget.turn;
    _set(null);
    if (turn == null || text == null || text == (knob.value ?? '')) return;
    // A text can be empty, but not where the code has nothing at all.
    if (knob.takes == 'text') return turn(text.isEmpty && knob.canGoBack && knob.usual == null ? null : text);
    // Without a number, it is again what the code says.
    if (text.trim().isNotEmpty) {
      turn(text.trim());
    } else if (knob.canGoBack) {
      turn(null);
    }
  }

  KeyEventResult _onKey(KeyEvent event) {
    final key = event.logicalKey, knob = widget.knob;
    final by = key == LogicalKeyboardKey.arrowUp ? 1 : key == LogicalKeyboardKey.arrowDown ? -1 : 0;
    var said = KeyEventResult.ignored;
    if (key == LogicalKeyboardKey.enter || key == LogicalKeyboardKey.numpadEnter) {
      if (event is KeyDownEvent) _commit();
    } else if (key == LogicalKeyboardKey.escape) {
      _set(null);
    } else if (by != 0 && knob.takes != 'text') {
      final typed = _typed?.trim() ?? '', from = typed.isEmpty ? knob.value : typed;
      _set(null);
      widget.turn!(stepped(Knob({...knob.json, 'value': from}), by * (HardwareKeyboard.instance.isShiftPressed ? 10 : 1)));
      said = KeyEventResult.handled;
    } else {
      return said;
    }
    // Once it is drawn again. Whoever types on wants another value and not more digits.
    WidgetsBinding.instance.addPostFrameCallback((_) => _typing.currentState?.pickAll());
    return said;
  }

  @override
  Widget build(BuildContext context) {
    final knob = widget.knob, style = DefaultTextStyle.of(context).style, soft = Look.of(context).colours.soft;
    if (widget.turn == null) {
      final none = knob.value == null;
      return Center(child: Text(
        knob.value ?? noValue, maxLines: 1, softWrap: false, overflow: TextOverflow.ellipsis, textAlign: TextAlign.center,
        style: none ? TextStyle(color: soft) : null,
      ));
    }
    return Padding(padding: const EdgeInsets.symmetric(horizontal: 3), child: Align(alignment: Alignment.center, child: Typing(
      key: _typing, words: widget.words, value: _typed ?? knob.value ?? '', hint: noValue, hintColour: Look.of(context).colours.soft, style: style,
      align: TextAlign.center, isPicked: true, focus: _focus,
      onType: _set, onLeave: _commit, onKey: _onKey,
    )));
  }
}
