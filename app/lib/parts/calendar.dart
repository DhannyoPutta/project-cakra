// A calendar for a first and a last day. The arrow keys go from day to day, and page up and down
// from month to month.

import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';

import '../look/theme.dart';
import '../look/wear.dart';
import 'button.dart';
import 'days.dart';
import 'press.dart';

class Days extends StatefulWidget {
  const Days({super.key, required this.from, required this.to, required this.near, required this.onPick});
  final String? from, to;

  /// A day that is worth seeing while none is chosen.
  final String near;
  final ValueChanged<Span> onPick;

  @override
  State<Days> createState() => _DaysState();
}

class _DaysState extends State<Days> {
  static const _week = ['Mo', 'Tu', 'We', 'Th', 'Fr', 'Sa', 'Su'];

  /// The one that the keyboard comes to.
  late String _at = _chosen;

  /// The first day, if the last click chose it.
  String? _began;
  final _nodes = <String, FocusNode>{};

  String get _chosen => widget.from ?? widget.to ?? widget.near;

  @override
  void didUpdateWidget(Days old) {
    super.didUpdateWidget(old);
    // Another day was typed.
    if ((old.from ?? old.to ?? old.near) != _chosen) _at = _chosen;
  }

  @override
  void dispose() {
    for (final node in _nodes.values) {
      node.dispose();
    }
    super.dispose();
  }

  void _go(String day) {
    setState(() => _at = day);
    // It can be in a month that is not drawn yet.
    WidgetsBinding.instance.addPostFrameCallback((_) {
      if (mounted) _nodes[_at]?.requestFocus();
    });
  }

  String _turned(int by) => inMonth(_at, monthAfter(monthOf(_at), by));

  KeyEventResult _onKey(FocusNode _, KeyEvent event) {
    if (event is KeyUpEvent) return KeyEventResult.ignored;
    final next = switch (event.logicalKey) {
      LogicalKeyboardKey.arrowLeft => moved(_at, -1),
      LogicalKeyboardKey.arrowRight => moved(_at, 1),
      LogicalKeyboardKey.arrowUp => moved(_at, -7),
      LogicalKeyboardKey.arrowDown => moved(_at, 7),
      LogicalKeyboardKey.pageUp => _turned(-1),
      LogicalKeyboardKey.pageDown => _turned(1),
      _ => null,
    };
    if (next == null) return KeyEventResult.ignored;
    _go(next);
    return KeyEventResult.handled;
  }

  void _press(String day) {
    setState(() => _at = day);
    final next = clicked((from: widget.from, to: widget.to), day, _began);
    _began = next.from == day ? day : null;
    widget.onPick(next);
  }

  @override
  Widget build(BuildContext context) {
    final look = Look.of(context), colours = look.colours, month = monthOf(_at), all = weeksOf(month);
    // Those of another month go, except the one that has the keyboard until the next one takes it.
    _nodes.removeWhere((day, node) {
      final isGone = !all.contains(day) && !node.hasFocus;
      if (isGone) WidgetsBinding.instance.addPostFrameCallback((_) => node.dispose());
      return isGone;
    });
    for (final day in all) {
      (_nodes[day] ??= FocusNode()).skipTraversal = day != _at;
    }
    return Semantics(container: true, explicitChildNodes: true, label: 'Calendar', child: SizedBox(width: 216, child: Column(
      mainAxisSize: MainAxisSize.min, spacing: Gaps.xs,
      children: [
        SizedBox(height: Heights.low, child: Row(mainAxisAlignment: MainAxisAlignment.spaceBetween, children: [
          SignButton(isLow: true, words: 'The month before', sign: Signs.back, onPress: () => setState(() => _at = _turned(-1))),
          Semantics(container: true, liveRegion: true, child: Text(monthWords(month),
            style: look.words(size: Fonts.calm, line: Fonts.line, weight: Fonts.strong))),
          SignButton(isLow: true, words: 'The next month', sign: Signs.forward, onPress: () => setState(() => _at = _turned(1))),
        ])),
        Focus(canRequestFocus: false, skipTraversal: true, onKeyEvent: _onKey, child: Column(mainAxisSize: MainAxisSize.min, spacing: 2, children: [
          ExcludeSemantics(child: Row(children: [
            for (final day in _week)
              Expanded(child: Text(day, textAlign: TextAlign.center, style: look.words(size: Fonts.small, line: 26, colour: colours.soft))),
          ])),
          for (var i = 0; i < all.length; i += 7)
            Row(children: [
              for (final day in all.skip(i).take(7)) Expanded(key: ValueKey(day), child: _day(day, month)),
              // The very last week ends early.
              for (var j = all.length; j < i + 7; j++) const Expanded(child: SizedBox()),
            ]),
        ])),
      ],
    )));
  }

  Widget _day(String day, String month) {
    final Days(:from, :to) = widget;
    final isEnd = day == from || day == to, hasBoth = from != null && to != null && from != to;
    final isBetween = from != null && to != null && day.compareTo(from) > 0 && day.compareTo(to) < 0;
    return Press(
      about: dayWords(day), isOn: isEnd, onPress: () => _press(day), focus: _nodes[day], round: Shapes.roundItem, ring: -Shapes.focus,
      builder: (context, now) {
        final look = Look.of(context), colours = look.colours;
        Radius corner(bool isRound) => Radius.circular(isRound ? Shapes.roundItem : 0);
        final isLeftRound = !isBetween && !(hasBoth && day == to), isRightRound = !isBetween && !(hasBoth && day == from);
        return Container(
          height: 26, alignment: Alignment.center,
          decoration: BoxDecoration(
            color: isEnd ? colours.main : isBetween ? colours.picked : now.isOver ? colours.hover : null,
            borderRadius: BorderRadius.horizontal(left: corner(isLeftRound), right: corner(isRightRound)),
          ),
          child: Text('${int.parse(day.substring(8))}', style: look.words(
            size: Fonts.calm, line: Fonts.line, weight: isEnd ? Fonts.strong : Fonts.plain,
            colour: isEnd ? colours.onMain : monthOf(day) == month ? colours.text : colours.onOff,
          ).copyWith(fontFeatures: const [FontFeature.tabularFigures()])),
        );
      },
    );
  }
}
