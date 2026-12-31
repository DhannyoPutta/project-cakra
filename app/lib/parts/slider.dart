// A number that is quicker to show than to type: one handle on a line, or two for a range.

import 'dart:math';

import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';

import '../hold.dart';
import '../look/colours.dart';
import '../look/theme.dart';
import '../look/wear.dart';
import 'marking.dart';
import 'press.dart';

/// How a value is written beside it, such as with `%`.
typedef Saying = String Function(num value);

const _handle = 16.0;

double _shareOf(num value, num from, num to) => to > from ? ((value - from) / (to - from)).clamp(0, 1).toDouble() : 0;

/// On a step, and without the dust of adding steps such as 0.1.
num _onStep(num value, num from, num to, num step) {
  final one = double.parse(min(to, from + ((value - from) / step + 0.5).floor() * step).toStringAsPrecision(12));
  return one == one.roundToDouble() ? one.toInt() : one;
}

String _plain(num value) => '$value';

class Slider extends StatelessWidget {
  const Slider({
    super.key, required this.words, required this.value, required this.from, required this.to, required this.onSlide, this.step = 1, this.say = _plain,
    this.isOff = false,
    this.width = 180,
  });

  /// What is chosen here.
  final String words;
  final num value, from, to, step;
  final ValueChanged<num> onSlide;
  final Saying say;
  final bool isOff;

  /// Of the line alone.
  final double width;

  @override
  Widget build(BuildContext context) => _Beside(
    isOff: isOff, words: say(value),
    child: _Way(names: [words], values: [value], from: from, to: to, step: step, say: say, isOff: isOff, width: width, onSlide: (_, value) => onSlide(value)),
  );
}

typedef Ends = ({num from, num to});

/// Two handles that never go past each other.
class Range extends StatelessWidget {
  const Range({
    super.key, required this.words, required this.value, required this.from, required this.to, required this.onSlide, this.step = 1, this.say = _plain,
    this.isOff = false,
    this.width = 180,
  });

  final String words;
  final Ends value;
  final num from, to, step;
  final ValueChanged<Ends> onSlide;
  final Saying say;
  final bool isOff;
  final double width;

  @override
  Widget build(BuildContext context) => Semantics(container: true, explicitChildNodes: true, label: words, child: _Beside(
    isOff: isOff, words: '${say(value.from)} to ${say(value.to)}',
    child: _Way(
      names: ['$words, from', '$words, to'], values: [value.from, value.to], from: from, to: to, step: step, say: say, isOff: isOff, width: width,
      onSlide: (which, one) => onSlide(which == 0 ? (from: min(one, value.to), to: value.to) : (from: value.from, to: max(one, value.from))),
    ),
  ));
}

class _Beside extends StatelessWidget {
  const _Beside({required this.isOff, required this.words, required this.child});
  final bool isOff;
  final String words;
  final Widget child;

  @override
  Widget build(BuildContext context) {
    final look = Look.of(context);
    return Row(mainAxisSize: MainAxisSize.min, spacing: Gaps.m, children: [
      child,
      ExcludeSemantics(child: Text(words, maxLines: 1, style: look.words(size: Fonts.calm, line: Fonts.line, colour: isOff ? look.colours.onOff : null)
          .copyWith(fontFeatures: const [FontFeature.tabularFigures()]))),
    ]);
  }
}

/// The line with one or two handles.
class _Way extends StatefulWidget {
  const _Way({
    required this.names, required this.values, required this.from, required this.to, required this.step, required this.say, required this.isOff,
    required this.width,
    required this.onSlide,
  });
  final List<String> names;
  final List<num> values;
  final num from, to, step;
  final Saying say;
  final bool isOff;
  final double width;
  final void Function(int which, num value) onSlide;

  @override
  State<_Way> createState() => _WayState();
}

class _WayState extends State<_Way> {
  final _hold = Hold();
  late final _nodes = [for (final _ in widget.names) FocusNode()];

  /// The one that the keyboard came to.
  int? _ringed;

  @override
  void initState() {
    super.initState();
    watchKeys();
  }

  @override
  void dispose() {
    _hold.dispose();
    for (final node in _nodes) {
      node.dispose();
    }
    super.dispose();
  }

  double _share(int i) => _shareOf(widget.values[i], widget.from, widget.to);

  /// Where the middle of a handle is.
  double _middle(int i) => _handle / 2 + _share(i) * (widget.width - _handle);

  num _at(double x) {
    final share = ((x - _handle / 2) / (widget.width - _handle)).clamp(0.0, 1.0);
    return _onStep(widget.from + share * (widget.to - widget.from), widget.from, widget.to, widget.step);
  }

  int _which(double x) {
    if (_nodes.length == 1) return 0;
    final isOnFirst = (x - _middle(0)).abs() <= _handle / 2, isOnLast = (x - _middle(1)).abs() <= _handle / 2;
    // Where both are at the end, only the first one can still go somewhere.
    if (isOnFirst && isOnLast) return _share(0) > 0.5 ? 0 : 1;
    if (isOnFirst || isOnLast) return isOnFirst ? 0 : 1;
    return x < _middle(0) || (x < _middle(1) && x - _middle(0) < _middle(1) - x) ? 0 : 1;
  }

  void _slide(int which, num value) {
    if (value != widget.values[which]) widget.onSlide(which, value);
  }

  void _press(PointerDownEvent event) {
    if (widget.isOff || event.buttons != 1) return;
    final box = context.findRenderObject()! as RenderBox, x = event.localPosition.dx, which = _which(x);
    // A handle does not jump to the middle of the pointer.
    final off = (x - _middle(which)).abs() <= _handle / 2 ? x - _middle(which) : 0.0;
    _nodes[which].requestFocus();
    if (off == 0) _slide(which, _at(x));
    _hold.begin(event, move: (event) => _slide(which, _at(box.globalToLocal(event.position).dx - off)));
  }

  KeyEventResult _onKey(int which, KeyEvent event) {
    if (event is KeyUpEvent || widget.isOff) return KeyEventResult.ignored;
    final _Way(:from, :to, :step, :values) = widget;
    // As in browsers, a page is a tenth of the way.
    final page = max(step, ((to - from) / 10 / step).floor() * step), value = values[which];
    final next = switch (event.logicalKey) {
      LogicalKeyboardKey.arrowRight || LogicalKeyboardKey.arrowUp => value + step,
      LogicalKeyboardKey.arrowLeft || LogicalKeyboardKey.arrowDown => value - step,
      LogicalKeyboardKey.pageUp => value + page,
      LogicalKeyboardKey.pageDown => value - page,
      LogicalKeyboardKey.home => from,
      LogicalKeyboardKey.end => to,
      _ => null,
    };
    if (next == null) return KeyEventResult.ignored;
    setState(() => _ringed = which);
    _turn(which, next);
    return KeyEventResult.handled;
  }

  void _turn(int which, num next) => _slide(which, _onStep(next.clamp(widget.from, widget.to), widget.from, widget.to, widget.step));

  @override
  Widget build(BuildContext context) {
    final _Way(:names, :values, :from, :to, :step, :say, :isOff, :width) = widget;
    final colours = Look.of(context).colours;
    return MouseRegion(cursor: isOff ? SystemMouseCursors.basic : SystemMouseCursors.click, child: OwnHands(isDragged: true, child: Listener(
      behavior: HitTestBehavior.opaque, onPointerDown: _press,
      child: SizedBox(width: width, height: Heights.low, child: CustomPaint(
        painter: _WayPainter(colours, start: names.length == 1 ? 0 : _share(0), end: _share(names.length - 1), isOff: isOff),
        child: Stack(clipBehavior: Clip.none, children: [
          for (var i = 0; i < names.length; i++)
            Positioned(left: _middle(i) - _handle / 2, top: (Heights.low - _handle) / 2, child: Semantics(
              container: true, slider: true, enabled: !isOff, label: names[i], value: say(values[i]),
              increasedValue: say(min(to, values[i] + step)), decreasedValue: say(max(from, values[i] - step)),
              onIncrease: isOff ? null : () => _turn(i, values[i] + step), onDecrease: isOff ? null : () => _turn(i, values[i] - step),
              child: Focus(
                focusNode: _nodes[i], canRequestFocus: !isOff, onKeyEvent: (_, event) => _onKey(i, event),
                onFocusChange: (hasFocus) => setState(() => _ringed = hasFocus && isByKey ? i : _ringed == i ? null : _ringed),
                child: CustomPaint(
                  foregroundPainter: _ringed == i ? RingPainter(colours.main, round: _handle / 2) : null,
                  child: SizedBox.square(dimension: _handle, child: DecoratedBox(decoration: BoxDecoration(color: isOff ? colours.onOff : colours.knob,
                    shape: BoxShape.circle))),
                ),
              ),
            )),
        ]),
      )),
    )));
  }
}

/// The whole line, and the part of it that is chosen.
class _WayPainter extends CustomPainter {
  const _WayPainter(this.colours, {required this.start, required this.end, required this.isOff});
  final Colours colours;
  final double start, end;
  final bool isOff;

  @override
  void paint(Canvas canvas, Size size) {
    void line(double from, double to, Color colour) =>
        canvas.drawRRect(RRect.fromLTRBR(from, size.height / 2 - 2, to, size.height / 2 + 2, const Radius.circular(Shapes.roundTag)), Paint()..color = colour);
    double at(double share) => _handle / 2 + share * (size.width - _handle);
    line(0, size.width, colours.tagEdge);
    if (!isOff) line(start == 0 ? 0 : at(start), at(end), colours.main);
  }

  @override
  bool shouldRepaint(_WayPainter old) => old.colours != colours || old.start != start || old.end != end || old.isOff != isOff;
}
