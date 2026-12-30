// One of many: a field that opens a list. What opened it keeps the keyboard, and the lines only
// show where one is.

import 'dart:math';

import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';

import '../look/theme.dart';
import '../look/wear.dart';
import 'above.dart';
import 'button.dart';
import 'frame.dart';
import 'hint.dart';
import 'pick.dart';
import 'press.dart';

class Choice {
  const Choice(this.value, {this.words, this.colour, this.isOff = false});
  final String value;

  /// Without them, the value itself shows.
  final String? words;

  /// Shows it in front of the words.
  final Color? colour;

  /// It only says something, and cannot be chosen.
  final bool isOff;

  String get shown => words ?? value;
}

/// The `List` of the page.
class PickList extends StatefulWidget {
  const PickList({
    super.key, required this.words, required this.value, required this.all, required this.onPick, this.hint, this.kind = 'field', this.isCode = false,
    this.isLow = false, this.isOff = false, this.width, this.focus,
  });

  /// What is chosen here.
  final String words;
  final String value;
  final List<Choice> all;
  final ValueChanged<String> onPick;

  /// Stands there while nothing of the list is chosen.
  final String? hint;

  /// `text` looks like a button among words, for one that adds something. `bare` is only the words
  /// and a small sign at the right, for the line of a value, which has an edge already.
  final String kind;

  /// Names or pieces of code.
  final bool isCode;
  final bool isLow, isOff;

  /// Without it, as wide as its words.
  final double? width;
  final FocusNode? focus;

  @override
  State<PickList> createState() => _PickListState();
}

class _PickListState extends State<PickList> {
  FocusNode? _own;
  FocusNode get _focus => widget.focus ?? (_own ??= FocusNode());

  /// The line under the pointer or the keys, while it is open.
  int? _at;
  String _letters = '';
  DateTime _when = DateTime(0);

  bool get _isOpen => _at != null;
  int get _chosen => widget.all.indexWhere((one) => one.value == widget.value && !one.isOff);

  void _open() {
    if (widget.isOff || widget.all.isEmpty) return;
    // Without the keyboard, nothing would close the list.
    _focus.requestFocus();
    _go(max(0, _chosen));
  }

  void _go(int? line) {
    if (mounted) setState(() => _at = line);
  }

  void _close() {
    if (_isOpen) _go(null);
  }

  void _take(int line) {
    final one = line < widget.all.length ? widget.all[line] : null;
    if (one?.isOff ?? false) return;
    _close();
    if (one != null && one.value != widget.value) widget.onPick(one.value);
  }

  bool get _isTyping => DateTime.now().difference(_when) < together;

  /// What fits to the letters so far, from the line that is chosen now.
  void _jump(String letter) {
    _letters = _isTyping ? _letters + letter : letter;
    _when = DateTime.now();
    final line = lineWith(_letters, [for (final one in widget.all) one.shown], _at ?? _chosen);
    if (line != null) _isOpen ? _go(line) : _take(line);
  }

  KeyEventResult _onKey(FocusNode _, KeyEvent event) {
    if (event is KeyUpEvent) return KeyEventResult.ignored;
    final key = event.logicalKey, keys = HardwareKeyboard.instance, isArrow = key == LogicalKeyboardKey.arrowDown || key == LogicalKeyboardKey.arrowUp;
    if (widget.isOff || keys.isControlPressed || keys.isMetaPressed || (keys.isAltPressed && !isArrow)) return KeyEventResult.ignored;
    final isEnter = key == LogicalKeyboardKey.enter || key == LogicalKeyboardKey.numpadEnter || (key == LogicalKeyboardKey.space && !_isTyping);
    final letter = event.character, isLetter = letter != null && letter.runes.length == 1 && letter.runes.first >= 32 && letter.runes.first != 127;
    if (_at case final at?) {
      final next = nextLine(key, at, widget.all.length);
      if (next != null) {
        _go(next);
      } else if (isEnter) {
        if (event is KeyDownEvent) _take(at);
      } else if (key == LogicalKeyboardKey.escape) {
        // It closes the list, and not also what the list stands in.
        _close();
      } else if (key == LogicalKeyboardKey.tab) {
        _close();
        return KeyEventResult.ignored;
      } else if (isLetter) {
        _jump(letter);
      } else {
        return KeyEventResult.ignored;
      }
    } else if (isArrow || isEnter) {
      if (event is KeyDownEvent || isArrow) _open();
    } else if (isLetter) {
      _jump(letter);
    } else {
      return KeyEventResult.ignored;
    }
    return KeyEventResult.handled;
  }

  @override
  void initState() {
    super.initState();
    _focus.addListener(_onFocus);
  }

  void _onFocus() {
    if (!_focus.hasFocus) _close();
  }

  @override
  void didUpdateWidget(PickList old) {
    super.didUpdateWidget(old);
    if (old.focus != widget.focus) {
      (old.focus ?? _own)?.removeListener(_onFocus);
      _focus.addListener(_onFocus);
    }
    if (_at case final at? when at >= widget.all.length) _at = widget.all.isEmpty ? null : widget.all.length - 1;
  }

  @override
  void dispose() {
    _focus.removeListener(_onFocus);
    _own?.dispose();
    super.dispose();
  }

  Widget _face(BuildContext context, Pressed now) {
    final PickList(:kind, :isCode, :isLow, :isOff, :hint, :value, :width) = widget;
    final look = Look.of(context), colours = look.colours;
    final shown = _chosen < 0 ? null : widget.all[_chosen], words = shown?.shown ?? hint ?? value;
    final isText = kind == 'text', isOver = now.isOver, isActive = _isOpen || now.isFocused;
    if (kind == 'bare') {
      final style = DefaultTextStyle.of(context).style.merge(const TextStyle(fontFamily: Fonts.code, fontFamilyFallback: Fonts.otherCode));
      return SizedBox(height: 26, width: double.infinity, child: Stack(alignment: Alignment.centerRight, children: [
        Padding(
          padding: const EdgeInsets.only(left: Gaps.xs, right: 22),
          child: Align(alignment: Alignment.centerRight, child: Text(words, maxLines: 1, softWrap: false, overflow: TextOverflow.ellipsis, style: style)),
        ),
        Positioned(right: 6, child: Shape(Signs.hide, size: 11, colour: style.color)),
      ]));
    }
    final colour = isOff ? colours.onOff : !isText ? colours.text : isOver ? colours.linkHover : colours.medium;
    final row = Row(mainAxisSize: width == null ? MainAxisSize.min : MainAxisSize.max, spacing: Gaps.s, children: [
      if (shown?.colour case final colour?) Spot(colour),
      Flexible(fit: width == null ? FlexFit.loose : FlexFit.tight, child: Text(
        words, maxLines: 1, softWrap: false, overflow: TextOverflow.ellipsis,
        style: look.words(
          size: isLow ? Fonts.small : Fonts.calm, line: Fonts.line, colour: colour, isCode: isCode,
          decoration: isText && isOver ? TextDecoration.underline : null,
        ),
      )),
      if (!isText) Shape(Signs.hide, colour: colours.soft),
    ]);
    if (!isText) return Frame(isLow: isLow, isOff: isOff, isActive: isActive, isOver: isOver && !isOff, width: width, child: row);
    return CustomPaint(
      foregroundPainter: isActive ? RingPainter(colours.main, round: Shapes.roundButton) : null,
      child: SizedBox(height: isLow ? Heights.low : Heights.row, width: width, child: row),
    );
  }

  @override
  Widget build(BuildContext context) {
    final at = _at, all = widget.all, chosen = _chosen;
    return Above(
      isOpen: at != null, opener: _focus, onAway: _close, place: _Beside.new,
      above: (_) => at == null ? const SizedBox() : Lined(all: all, at: at, chosen: chosen, isCode: widget.isCode, opener: _focus, onPoint: _go, onTake: _take),
      child: Press(
        // While it is open, one hears the line that the keys are on.
        about: widget.words, value: at != null ? all[at].shown : chosen < 0 ? widget.hint ?? widget.value : all[chosen].shown,
        onPress: () => _isOpen ? _close() : _open(), isOff: widget.isOff, isOpen: _isOpen, focus: _focus, onKey: _onKey, ring: null, builder: _face,
      ),
    );
  }
}

/// The colour of something, in front of its words.
class Spot extends StatelessWidget {
  const Spot(this.colour, {super.key});
  final Color colour;

  @override
  Widget build(BuildContext context) =>
      SizedBox.square(dimension: 10, child: DecoratedBox(decoration: BoxDecoration(color: colour, shape: BoxShape.circle)));
}

class _Beside extends SingleChildLayoutDelegate {
  _Beside(this._around);
  final Rect _around;

  @override
  BoxConstraints getConstraintsForChild(BoxConstraints room) => BoxConstraints(maxWidth: room.maxWidth, maxHeight: roomBeside(_around, room.biggest));

  @override
  Offset getPositionForChild(Size room, Size own) {
    final (:left, :top, most: _) = putBeside(_around, own, room);
    return Offset(left, top);
  }

  @override
  bool shouldRelayout(_Beside old) => true;
}

/// The lines of an open list. Only those that show are built.
class Lined extends StatefulWidget {
  const Lined({
    super.key, required this.all, required this.at, required this.chosen, required this.opener, required this.onPoint, required this.onTake,
    this.isCode = false,
  });

  final List<Choice> all;

  /// The line under the pointer or the keys, and the one that is chosen. Below 0 for none.
  final int at, chosen;
  final bool isCode;
  final FocusNode opener;
  final ValueChanged<int> onPoint, onTake;

  @override
  State<Lined> createState() => _LinedState();
}

class _LinedState extends State<Lined> {
  static const _most = 420.0;
  ScrollController? _scroll;

  double get _long => widget.all.length * Heights.item + 2 * Gaps.xs;

  /// How far it has to be scrolled so that line `at` shows, and no farther.
  double _seen(double from, double high) {
    if (widget.at < 0) return from;
    final top = Gaps.xs + widget.at * Heights.item, bottom = top + Heights.item;
    return top < from ? top : bottom > from + high ? bottom - high : from;
  }

  @override
  void didUpdateWidget(Lined old) {
    super.didUpdateWidget(old);
    final scroll = _scroll;
    if (old.at == widget.at || scroll == null || !scroll.hasClients) return;
    final to = _seen(scroll.offset, scroll.position.viewportDimension);
    if (to != scroll.offset) scroll.jumpTo(to);
  }

  @override
  void dispose() {
    _scroll?.dispose();
    super.dispose();
  }

  /// How wide the widest of the words is. In a very long list, only the longest ones are measured.
  double _wide(TextStyle style, TextScaler scaler) {
    var words = [for (final one in widget.all) one.shown];
    if (words.length > 100) words = (words..sort((a, b) => b.length - a.length)).take(20).toList();
    var wide = 0.0;
    for (final one in words) {
      wide = max(wide, wideOf(one, style, scaler));
    }
    return wide;
  }

  @override
  Widget build(BuildContext context) {
    final Lined(:all, :at, :chosen, :isCode, :opener, :onPoint, :onTake) = widget;
    final look = Look.of(context), colours = look.colours;
    final style = look.words(size: Fonts.calm, line: Heights.item, isCode: isCode), window = MediaQuery.sizeOf(context);
    final spot = all.any((one) => one.colour != null) ? 10 + Gaps.s : 0.0, around = Above.rectOf(opener);
    // The edge, the room in it, and the room in a line with its tick.
    final beside = 2 * Shapes.line + 2 * Gaps.xs + Gaps.s + 16 + Gaps.s + spot + Gaps.m;
    final needs = _wide(style, MediaQuery.textScalerOf(context)) + beside, most = min(_most, window.width - Gaps.l);
    final width = max(around.width, min(needs, most)), high = min(_long, max(0.0, roomBeside(around, window) - 2 * Shapes.line));
    final scroll = _scroll ??= ScrollController(initialScrollOffset: _seen(0, high));
    return Raised(child: SizedBox(
      width: max(0, width - 2 * Shapes.line), height: high,
      child: ListView.builder(
        controller: scroll, itemExtent: Heights.item, itemCount: all.length, padding: const EdgeInsets.all(Gaps.xs),
        itemBuilder: (context, line) {
          final one = all[line], isAt = line == at && !one.isOff, colour = one.isOff ? colours.onOff : colours.text;
          final row = Semantics(
            container: true, button: true, enabled: !one.isOff, selected: line == chosen, label: one.shown, onTap: one.isOff ? null : () => onTake(line),
            child: MouseRegion(
              cursor: one.isOff ? SystemMouseCursors.basic : SystemMouseCursors.click, onHover: (_) => line == at ? null : onPoint(line),
              child: GestureDetector(
                behavior: HitTestBehavior.opaque, excludeFromSemantics: true, onTap: () => onTake(line),
                child: ExcludeSemantics(child: Container(
                  padding: const EdgeInsets.only(left: Gaps.s, right: Gaps.m),
                  decoration: BoxDecoration(color: isAt ? colours.picked : null, borderRadius: BorderRadius.circular(Shapes.roundItem)),
                  child: Row(spacing: Gaps.s, children: [
                    if (line == chosen) Shape(Signs.tick, colour: colours.medium) else const SizedBox(width: 16),
                    if (one.colour case final colour?) Spot(colour),
                    Expanded(child: Text(one.shown, maxLines: 1, softWrap: false, overflow: TextOverflow.ellipsis, style: style.copyWith(color: colour))),
                  ]),
                )),
              ),
            ),
          );
          return needs > width && wideOf(one.shown, style, MediaQuery.textScalerOf(context)) + beside > width ? Hint(words: one.shown, child: row) : row;
        },
      ),
    ));
  }
}

/// How wide some words are in one line.
double wideOf(String words, TextStyle style, [TextScaler scaler = TextScaler.noScaling]) {
  final painter = TextPainter(text: TextSpan(text: words, style: style), textDirection: TextDirection.ltr, textScaler: scaler, maxLines: 1)..layout();
  final wide = painter.width;
  painter.dispose();
  // Or the last letter could be cut because of dust.
  return wide.ceilToDouble();
}
