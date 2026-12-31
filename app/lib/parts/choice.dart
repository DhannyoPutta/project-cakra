// Choosing without a list: one of a few that all show, beside or below each other, a box to tick,
// and a switch for what happens at once.

import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';

import '../look/colours.dart';
import '../look/theme.dart';
import '../look/wear.dart';
import 'button.dart';
import 'marking.dart';
import 'press.dart';

/// One of several that show at once. The arrow keys choose the next one, and round. Tab comes to
/// all of them only once.
class OneBy extends StatefulWidget {
  const OneBy({super.key, required this.words, required this.at, required this.names, required this.onPick, required this.builder, this.isFirst = false, this.onEnter});

  /// What is chosen here.
  final String words;

  /// The chosen one, below 0 for none.
  final int at;
  final List<String> names;
  final ValueChanged<int> onPick;
  final bool isFirst;

  /// Enter sends what it stands in.
  final VoidCallback? onEnter;

  /// `one` makes a widget that can be clicked and that a screen reader knows as one of them.
  final Widget Function(BuildContext context, bool isFocused, Widget Function(int i, Widget Function(bool isOver) face) one) builder;

  @override
  State<OneBy> createState() => _OneByState();
}

class _OneByState extends State<OneBy> {
  final _focus = FocusNode();
  bool _isByKey = false;
  int? _over;

  /// Where a key went that no frame shows yet. The next one goes on from there.
  int? _gone;

  @override
  void initState() {
    super.initState();
    watchKeys();
    if (widget.isFirst) _focus.requestFocus();
  }

  @override
  void dispose() {
    _focus.dispose();
    super.dispose();
  }

  KeyEventResult _onKey(FocusNode _, KeyEvent event) {
    final key = event.logicalKey, keys = HardwareKeyboard.instance, count = widget.names.length;
    if (event is KeyUpEvent || keys.isControlPressed || keys.isMetaPressed || keys.isAltPressed) return KeyEventResult.ignored;
    final by = key == LogicalKeyboardKey.arrowRight || key == LogicalKeyboardKey.arrowDown ? 1 : key == LogicalKeyboardKey.arrowLeft
      || key == LogicalKeyboardKey.arrowUp ? -1 : 0;
    if (by != 0) {
      final at = _gone ?? widget.at, next = at < 0 ? (by > 0 ? 0 : count - 1) : (at + by) % count;
      if (_gone == null) WidgetsBinding.instance.addPostFrameCallback((_) => _gone = null);
      setState(() => _isByKey = true);
      _gone = next;
      widget.onPick(next);
    } else if (key == LogicalKeyboardKey.space) {
      if (widget.at < 0) widget.onPick(0);
    } else if (widget.onEnter case final send? when event is KeyDownEvent && (key == LogicalKeyboardKey.enter || key == LogicalKeyboardKey.numpadEnter)) {
      send();
    } else {
      return KeyEventResult.ignored;
    }
    return KeyEventResult.handled;
  }

  void _press(int i) {
    _focus.requestFocus();
    if (i != widget.at) widget.onPick(i);
  }

  void _hover(int i, bool isOver) {
    if (isOver ? _over != i : _over == i) setState(() => _over = isOver ? i : null);
  }

  Widget _one(int i, Widget Function(bool isOver) face) => Semantics(
    container: true, inMutuallyExclusiveGroup: true, checked: i == widget.at, label: widget.names[i], onTap: () => _press(i),
    child: MouseRegion(
      cursor: SystemMouseCursors.click, onEnter: (_) => _hover(i, true), onExit: (_) => _hover(i, false),
      child: Tapped(onTap: () => _press(i),
        child: ExcludeSemantics(child: face(_over == i))),
    ),
  );

  @override
  Widget build(BuildContext context) => Semantics(
    container: true, label: widget.words, value: widget.at < 0 ? null : widget.names[widget.at],
    child: Focus(
      focusNode: _focus, onKeyEvent: _onKey, onFocusChange: (_) => setState(() => _isByKey = isByKey),
      child: Semantics(explicitChildNodes: true, child: widget.builder(context, _focus.hasPrimaryFocus && _isByKey, _one)),
    ),
  );
}

/// Beside each other.
class OneOf<T> extends StatelessWidget {
  const OneOf({super.key, required this.words, required this.all, required this.value, required this.onPick, this.isFirst = false, this.isLow = false, this.onEnter});

  /// What is chosen here.
  final String words;

  /// Up to three, each with its words. More of them go into a `PickList`.
  final List<(T, String)> all;
  final T value;
  final ValueChanged<T> onPick;
  final bool isFirst, isLow;
  final VoidCallback? onEnter;

  @override
  Widget build(BuildContext context) {
    final look = Look.of(context), colours = look.colours;
    return OneBy(
      words: words, at: all.indexWhere((one) => one.$1 == value), names: [for (final (_, words) in all) words], onPick: (i) => onPick(all[i].$1),
      isFirst: isFirst, onEnter: onEnter,
      builder: (context, isFocused, one) => CustomPaint(
        foregroundPainter: isFocused ? RingPainter(colours.main, round: Shapes.roundButton) : null,
        child: Container(
          height: isLow ? Heights.low : Heights.row, padding: EdgeInsets.all(isLow ? 1 : 2),
          decoration: BoxDecoration(
            color: colours.well, border: Border.all(color: colours.tagEdge, width: Shapes.line), borderRadius: BorderRadius.circular(Shapes.roundButton),
          ),
          child: Row(mainAxisSize: MainAxisSize.min, spacing: 2, children: [
            for (final (i, (each, words)) in all.indexed)
              one(i, (isOver) => Container(
                alignment: Alignment.center, padding: EdgeInsets.symmetric(horizontal: isLow ? Gaps.s : Gaps.m),
                decoration: BoxDecoration(color: each == value ? colours.picked : null, borderRadius: BorderRadius.circular(Shapes.roundItem)),
                child: Text(words, maxLines: 1, softWrap: false, style: look.words(
                  size: isLow ? Fonts.small : Fonts.calm, line: Fonts.line, colour: isOver || each == value ? colours.text : colours.soft,
                )),
              )),
          ]),
        ),
      ),
    );
  }
}

/// Below each other, with a tick before the chosen one, for a small window that stays open.
class Lines<T> extends StatelessWidget {
  const Lines({super.key, required this.words, required this.all, required this.value, required this.onPick});
  final String words;
  final List<(T, String)> all;
  final T value;
  final ValueChanged<T> onPick;

  @override
  Widget build(BuildContext context) {
    final look = Look.of(context), colours = look.colours;
    return OneBy(
      words: words, at: all.indexWhere((one) => one.$1 == value), names: [for (final (_, words) in all) words], onPick: (i) => onPick(all[i].$1),
      builder: (context, isFocused, one) => Column(crossAxisAlignment: CrossAxisAlignment.stretch, mainAxisSize: MainAxisSize.min, children: [
        for (final (i, (each, words)) in all.indexed)
          one(i, (isOver) => CustomPaint(
            foregroundPainter: isFocused && each == value ? RingPainter(colours.main, round: Shapes.roundItem, away: -Shapes.focus) : null,
            child: Container(
              constraints: const BoxConstraints(minHeight: Heights.item), padding: const EdgeInsets.symmetric(horizontal: Gaps.s),
              decoration: BoxDecoration(color: isOver || each == value ? colours.picked : null, borderRadius: BorderRadius.circular(Shapes.roundItem)),
              child: Row(spacing: Gaps.s, children: [
                if (each == value) Shape(Signs.tick, colour: colours.main) else const SizedBox(width: 16),
                Expanded(child: Text(words, style: look.words(size: Fonts.calm, line: Fonts.line))),
              ]),
            ),
          )),
      ]),
    );
  }
}

class Tick extends StatelessWidget {
  const Tick(this.words, {super.key, required this.isOn, required this.onTurn, this.isSome = false, this.isOff = false, this.isWide = false, this.child,
    this.focus});

  /// What a screen reader says, and what stands there if there is no `child`.
  final String words;
  final bool isOn;

  /// Some of what it stands for is ticked, and some is not.
  final bool isSome;
  final bool isOff;

  /// As wide as there is room, such as for a `child` with something at its end.
  final bool isWide;
  final ValueChanged<bool> onTurn;
  final Widget? child;
  final FocusNode? focus;

  @override
  Widget build(BuildContext context) => _Turn(
    words, kind: 'tick', isOn: isOn, isSome: isSome, isOff: isOff, isWide: isWide, onTurn: () => onTurn(!isOn), round: Shapes.roundTag, focus: focus,
    box: (colours) {
      final isFull = isOn || isSome;
      return Container(
        width: 16, height: 16, alignment: Alignment.center,
        decoration: BoxDecoration(
          color: isOff ? colours.off : isFull ? colours.main : colours.well,
          border: Border.all(color: isOff ? colours.edge : isFull ? colours.main : colours.boxEdge, width: Shapes.line),
          borderRadius: BorderRadius.circular(Shapes.roundTag),
        ),
        child: isFull ? Shape(isSome ? Signs.some : Signs.tick, size: 12, line: Shapes.lineMark, colour: isOff ? colours.onOff : colours.onMain) : null,
      );
    },
    child: child,
  );
}

/// For what happens at once.
class Switch extends StatelessWidget {
  const Switch(this.words, {super.key, required this.isOn, required this.onTurn, this.child, this.focus, this.about, this.hint});
  final String words;

  /// For screen readers and under the pointer, where the words alone are too short.
  final String? about, hint;
  final bool isOn;
  final ValueChanged<bool> onTurn;
  final Widget? child;
  final FocusNode? focus;

  @override
  Widget build(BuildContext context) => _Turn(
    words, kind: 'switch', isOn: isOn, onTurn: () => onTurn(!isOn), round: Shapes.roundSwitch, focus: focus, about: about, hint: hint,
    box: (colours) => Container(
      width: 30, height: 18, padding: const EdgeInsets.all(2),
      decoration: BoxDecoration(color: isOn ? colours.main : colours.tagEdge, borderRadius: BorderRadius.circular(Shapes.roundSwitch)),
      child: AnimatedAlign(
        alignment: isOn ? Alignment.centerRight : Alignment.centerLeft,
        duration: MediaQuery.disableAnimationsOf(context) ? Duration.zero : const Duration(milliseconds: 120), curve: Curves.ease,
        child: SizedBox.square(dimension: 14, child: DecoratedBox(decoration: BoxDecoration(color: colours.knob, shape: BoxShape.circle))),
      ),
    ),
    child: child,
  );
}

/// A box with words behind it, which are pressed too.
class _Turn extends StatelessWidget {
  const _Turn(
    this.words, {required this.kind, required this.isOn, required this.onTurn, required this.box, required this.round, required this.child, required this.focus,
    this.isSome = false, this.isOff = false, this.isWide = false, this.about, this.hint,
  });

  final String words, kind;
  final String? about, hint;
  final bool isOn, isSome, isOff, isWide;
  final VoidCallback onTurn;
  final Widget Function(Colours colours) box;
  final double round;
  final Widget? child;
  final FocusNode? focus;

  @override
  Widget build(BuildContext context) => Press(
    onPress: onTurn, isOff: isOff, isOn: isOn, isSome: isSome, kind: kind, about: about ?? words, hint: hint, ring: null, focus: focus,
    builder: (context, now) {
      final look = Look.of(context), colours = look.colours;
      return ConstrainedBox(
        constraints: const BoxConstraints(minHeight: Heights.low),
        child: Row(mainAxisSize: isWide ? MainAxisSize.max : MainAxisSize.min, spacing: Gaps.s, children: [
          CustomPaint(foregroundPainter: now.isFocused ? RingPainter(colours.main, round: round) : null, child: box(colours)),
          Flexible(fit: isWide ? FlexFit.tight : FlexFit.loose, child: DefaultTextStyle.merge(
            style: look.words(size: Fonts.calm, line: Fonts.line, colour: DefaultTextStyle.of(context).style.color), child: child ?? Text(words),
          )),
        ]),
      );
    },
  );
}
