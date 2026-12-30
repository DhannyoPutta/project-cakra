// One of a few colours, each a small square, or an own one.

import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';

import '../hold.dart';
import '../look/mixing.dart';
import '../look/theme.dart';
import '../look/wear.dart';
import 'choice.dart';
import 'field.dart';
import 'hint.dart';
import 'popup.dart';
import 'press.dart';

final _own = RegExp(r'^#[0-9a-fA-F]{6}$');

String _hexOf(Color colour) => '#${(colour.toARGB32() & 0xffffff).toRadixString(16).padLeft(6, '0')}';

class Swatches extends StatefulWidget {
  const Swatches({super.key, required this.words, required this.all, required this.value, required this.onPick});

  /// What gets the colour.
  final String words;

  /// The name of each and its colour.
  final List<(String, Color)> all;

  /// One of the names, or an own colour as `#rrggbb`.
  final String value;
  final ValueChanged<String> onPick;

  @override
  State<Swatches> createState() => _SwatchesState();
}

class _SwatchesState extends State<Swatches> {
  final _opener = FocusNode();
  bool _isOpen = false;

  @override
  void dispose() {
    _opener.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final Swatches(:words, :all, :value, :onPick) = widget;
    final look = Look.of(context), colours = look.colours, chosen = all.indexWhere((one) => one.$1 == value);
    // It begins with the colour that shows now.
    final now = chosen >= 0 ? all[chosen].$2 : _own.hasMatch(value) ? readColour(value) : all.first.$2;
    return Padding(
      padding: const EdgeInsets.symmetric(horizontal: Gaps.s, vertical: Gaps.xs),
      child: Column(crossAxisAlignment: CrossAxisAlignment.start, mainAxisSize: MainAxisSize.min, spacing: Gaps.s, children: [
        Row(mainAxisSize: MainAxisSize.min, spacing: Gaps.s, children: [
          OneBy(
            words: words, at: chosen, names: [for (final (name, _) in all) name], onPick: (i) => onPick(all[i].$1),
            builder: (context, isFocused, one) => Row(mainAxisSize: MainAxisSize.min, spacing: Gaps.s, children: [
              for (final (i, (name, colour)) in all.indexed)
                Hint(words: name, child: one(i, (_) => _Square(colour: colour, isOn: i == chosen, isFocused: isFocused && i == chosen))),
            ]),
          ),
          Popup(
            title: 'Own colour', opener: _opener, isOpen: _isOpen, onClose: () => setState(() => _isOpen = false),
            children: [ColourPicker(value: now, onPick: (colour) => onPick(_hexOf(colour)))],
            child: Press(
              about: 'Own colour', hint: 'Own colour', isOpen: _isOpen, focus: _opener, ring: null, value: chosen < 0 ? value : null,
              onPress: () => setState(() => _isOpen = !_isOpen),
              builder: (context, now) => _Square(colour: chosen < 0 && _own.hasMatch(value) ? readColour(value) : null, isOn: chosen < 0,
                isFocused: now.isFocused),
            ),
          ),
        ]),
        Text(chosen >= 0 ? value : 'Own colour, $value', style: look.words(size: Fonts.calm, line: Fonts.line, colour: colours.text)),
      ]),
    );
  }
}

class _Square extends StatelessWidget {
  const _Square({required this.colour, required this.isOn, required this.isFocused});

  /// Without one, it has all kinds of them.
  final Color? colour;
  final bool isOn, isFocused;

  @override
  Widget build(BuildContext context) {
    final colours = Look.of(context).colours;
    return CustomPaint(
      foregroundPainter: isFocused || isOn ? RingPainter(isFocused ? colours.text : colours.main, round: Shapes.roundItem) : null,
      child: SizedBox.square(dimension: 24, child: DecoratedBox(decoration: BoxDecoration(
        color: colour, border: Border.all(color: colours.tagEdge, width: Shapes.line), borderRadius: BorderRadius.circular(Shapes.roundItem),
        gradient: colour != null ? null : SweepGradient(
          // As a clock, it begins at the top.
          transform: const GradientRotation(-1.5707963267948966),
          colors: [colours.extreme, colours.note, colours.light, colours.seriesBlue, colours.seriesPurple, colours.extreme],
        ),
      ))),
    );
  }
}

/// How strong and how bright a colour is, which one it is, and the same as `#rrggbb`. The page has
/// the one of the browser for this.
class ColourPicker extends StatefulWidget {
  const ColourPicker({super.key, required this.value, required this.onPick});
  final Color value;
  final ValueChanged<Color> onPick;

  @override
  State<ColourPicker> createState() => _ColourPickerState();
}

class _ColourPickerState extends State<ColourPicker> {
  /// Kept beside `value`, because grey and black do not say which colour they come from.
  late HSVColor _now = HSVColor.fromColor(widget.value);
  String? _typed;

  @override
  void didUpdateWidget(ColourPicker old) {
    super.didUpdateWidget(old);
    if (_hexOf(widget.value) != _hexOf(_now.toColor())) _now = HSVColor.fromColor(widget.value);
  }

  void _pick(HSVColor next) {
    setState(() {
      _now = next;
      _typed = null;
    });
    widget.onPick(next.toColor());
  }

  @override
  Widget build(BuildContext context) => Padding(
    padding: const EdgeInsets.symmetric(horizontal: Gaps.s, vertical: Gaps.xs),
    child: Column(crossAxisAlignment: CrossAxisAlignment.start, mainAxisSize: MainAxisSize.min, spacing: Gaps.m, children: [
      _Pad(
        words: 'How strong and how bright', said: '${(100 * _now.saturation).round()}% strong, ${(100 * _now.value).round()}% bright',
        size: const Size(200, 120),
        at: Offset(_now.saturation, 1 - _now.value), onMove: (at) => _pick(_now.withSaturation(at.dx).withValue(1 - at.dy)),
        gradients: [
          LinearGradient(colors: [const HSVColor.fromAHSV(1, 0, 0, 1).toColor(), HSVColor.fromAHSV(1, _now.hue, 1, 1).toColor()]),
          LinearGradient(
            begin: Alignment.topCenter, end: Alignment.bottomCenter, colors: [const HSVColor.fromAHSV(0, 0, 0, 0).toColor(),
              const HSVColor.fromAHSV(1, 0, 0, 0).toColor()],
          ),
        ],
      ),
      _Pad(
        words: 'Which colour', said: '${_now.hue.round()} of 360', size: const Size(200, 14), at: Offset(_now.hue / 360, 0.5), isLine: true,
        onMove: (at) => _pick(_now.withHue(at.dx * 360)),
        gradients: [LinearGradient(colors: [for (var hue = 0; hue <= 360; hue += 60) HSVColor.fromAHSV(1, hue.toDouble(), 1, 1).toColor()])],
      ),
      TextField(
        words: 'The colour as #rrggbb', value: _typed ?? _hexOf(widget.value), isCode: true, width: 200,
        isWrong: _typed != null && !_own.hasMatch(_typed!.trim()),
        onLeave: () => setState(() => _typed = null),
        onType: (text) {
          if (_own.hasMatch(text.trim())) _pick(HSVColor.fromColor(readColour(text.trim())));
          setState(() => _typed = text);
        },
      ),
    ]),
  );
}

/// A field of colours with a mark that goes with the pointer and the arrow keys.
class _Pad extends StatefulWidget {
  const _Pad({required this.words, required this.said, required this.size, required this.at, required this.onMove, required this.gradients,
    this.isLine = false});
  final String words, said;
  final Size size;

  /// Where the mark is, from 0 to 1 in both directions.
  final Offset at;
  final ValueChanged<Offset> onMove;
  final List<Gradient> gradients;

  /// It only goes to the left and the right.
  final bool isLine;

  @override
  State<_Pad> createState() => _PadState();
}

class _PadState extends State<_Pad> {
  final _hold = Hold(), _focus = FocusNode();
  bool _isByKey = false;

  @override
  void initState() {
    super.initState();
    watchKeys();
  }

  @override
  void dispose() {
    _hold.dispose();
    _focus.dispose();
    super.dispose();
  }

  void _go(Offset at) => widget.onMove(Offset(at.dx.clamp(0, 1), widget.isLine ? widget.at.dy : at.dy.clamp(0, 1)));

  KeyEventResult _onKey(FocusNode _, KeyEvent event) {
    if (event is KeyUpEvent) return KeyEventResult.ignored;
    final by = switch (event.logicalKey) {
      LogicalKeyboardKey.arrowLeft => const Offset(-0.01, 0),
      LogicalKeyboardKey.arrowRight => const Offset(0.01, 0),
      LogicalKeyboardKey.arrowUp => const Offset(0, -0.01),
      LogicalKeyboardKey.arrowDown => const Offset(0, 0.01),
      _ => null,
    };
    if (by == null) return KeyEventResult.ignored;
    _go(widget.at + (HardwareKeyboard.instance.isShiftPressed ? by * 10 : by));
    return KeyEventResult.handled;
  }

  @override
  Widget build(BuildContext context) {
    final _Pad(:words, :said, :size, :at, :gradients) = widget;
    final colours = Look.of(context).colours;
    Offset shareOf(Offset place) => Offset(place.dx / size.width, place.dy / size.height);
    return Semantics(
      container: true, slider: true, label: words, value: said,
      child: Focus(
        focusNode: _focus, onKeyEvent: _onKey, onFocusChange: (_) => setState(() => _isByKey = isByKey),
        child: MouseRegion(cursor: SystemMouseCursors.precise, child: Listener(
          behavior: HitTestBehavior.opaque,
          onPointerDown: (event) {
            final box = context.findRenderObject()! as RenderBox;
            _focus.requestFocus();
            _go(shareOf(event.localPosition));
            _hold.begin(event, move: (event) => _go(shareOf(box.globalToLocal(event.position))));
          },
          child: CustomPaint(
            size: size, painter: _PadPainter(gradients, at, colours.knob, colours.page),
            foregroundPainter: _focus.hasFocus && _isByKey ? RingPainter(colours.main, round: Shapes.roundTag) : null,
          ),
        )),
      ),
    );
  }
}

class _PadPainter extends CustomPainter {
  const _PadPainter(this.gradients, this.at, this.light, this.dark);
  final List<Gradient> gradients;
  final Offset at;

  /// Of the mark, so that it is easy to see on every colour.
  final Color light, dark;

  @override
  void paint(Canvas canvas, Size size) {
    final all = Offset.zero & size, box = RRect.fromRectAndRadius(all, const Radius.circular(Shapes.roundTag));
    for (final gradient in gradients) {
      canvas.drawRRect(box, Paint()..shader = gradient.createShader(all));
    }
    final spot = Offset(at.dx * size.width, at.dy * size.height);
    for (final (far, colour) in [(6.0, dark), (5.0, light)]) {
      canvas.drawCircle(spot, far, Paint()
        ..color = colour
        ..style = PaintingStyle.stroke
        ..strokeWidth = Shapes.lineChosen);
    }
  }

  @override
  bool shouldRepaint(_PadPainter old) => old.at != at || old.gradients != gradients;
}
