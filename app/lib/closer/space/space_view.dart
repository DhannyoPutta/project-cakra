// The thing itself, which one turns with the pointer, and what is under the pointer's hand: how to
// turn it, what the colours mean, and how much of it shows.

import 'dart:async';
import 'dart:math';
import 'dart:ui' as ui;

import 'package:flutter/gestures.dart';
import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';

import '../../hold.dart';
import '../../look/colours.dart';
import '../../look/theme.dart';
import '../../look/wear.dart';
import '../../parts/button.dart' show Working;
import '../../parts/chart/words.dart' show numberWords;
import '../../parts/press.dart' show RingPainter;
import '../../parts/scrolled.dart' show Note;
import '../../state.dart' show inGroups, large, sentence;
import '../span.dart' show stepFor;
import 'solid.dart';
import 'space_lens.dart';
import 'tones.dart';

/// A length with its unit, if the file has one.
String longWords(double long, String? unit) => '${unit == 'Å' ? long.toStringAsFixed(2) : numberWords(long)}${unit == null ? '' : ' $unit'}';

class SpaceView extends StatefulWidget {
  const SpaceView(this.lens, {super.key});
  final SpaceLens lens;

  @override
  State<SpaceView> createState() => _SpaceViewState();
}

class _SpaceViewState extends State<SpaceView> {
  final _hold = Hold(), _focus = FocusNode();
  bool _isRinged = false;
  double _scale = 1;

  /// How near that is what the wheel goes to. It stays until the wheel rests, because looking for it
  /// each time would take longer than drawing it.
  double? _depth;
  Timer? _rest;

  SpaceLens get _lens => widget.lens;

  @override
  void dispose() {
    _hold.dispose();
    _focus.dispose();
    _rest?.cancel();
    super.dispose();
  }

  void _onDown(PointerDownEvent event) {
    _focus.requestFocus();
    var last = event.position, isMoved = false;
    final turning = _lens.turning, isShift = HardwareKeyboard.instance.isShiftPressed;
    _hold.begin(event, move: (move) {
      if (!isMoved && (move.position - event.position).distance < unsteady) return;
      isMoved = true;
      _lens.moves();
      isShift ? turning.move(move.position - last) : turning.roll(move.position - last);
      last = move.position;
    }, drop: () => isMoved ? null : _lens.pickUnder(event.localPosition, isSecond: isShift));
  }

  void _zoom(double by, Offset at) {
    final turning = _lens.turning, old = turning.zoom, depth = _depth ??= _lens.depthAt(at);
    _lens.moves();
    turning.zoomAt(by, at, depth: depth);
    // What one goes to is nearer to the middle now.
    _depth = depth * old / turning.zoom;
    _rest?.cancel();
    _rest = Timer(const Duration(milliseconds: 300), () => _depth = null);
  }

  void _onSignal(PointerSignalEvent event) {
    if (event is PointerScaleEvent) return _zoom(event.scale, event.localPosition);
    if (event is! PointerScrollEvent) return;
    GestureBinding.instance.pointerSignalResolver.register(event, (_) {
      // With Shift, the wheel goes to the side on some computers.
      final far = event.scrollDelta.dy == 0 ? event.scrollDelta.dx : event.scrollDelta.dy;
      _zoom(exp(-far / 400), event.localPosition);
    });
  }

  KeyEventResult _onKey(FocusNode _, KeyEvent event) {
    final keys = HardwareKeyboard.instance, lens = _lens;
    if (event is KeyUpEvent || keys.isControlPressed || keys.isMetaPressed || keys.isAltPressed) return KeyEventResult.ignored;
    void go(double right, double down) {
      lens.moves();
      keys.isShiftPressed ? lens.turning.move(Offset(right, down) * 40) : lens.turning.roll(Offset(right, down) * lens.turning.room.shortestSide * 0.04);
    }

    switch (event.logicalKey) {
      case LogicalKeyboardKey.arrowLeft: go(-1, 0);
      case LogicalKeyboardKey.arrowRight: go(1, 0);
      case LogicalKeyboardKey.arrowUp: go(0, -1);
      case LogicalKeyboardKey.arrowDown: go(0, 1);
      case LogicalKeyboardKey.home: lens.turning.toStart();
      case LogicalKeyboardKey.end when lens.chosen != null: lens.show(lens.chosen!);
      case LogicalKeyboardKey.pageUp when lens.sum != null && lens.model > 0: lens.model--;
      case LogicalKeyboardKey.pageDown when lens.sum != null && lens.model < lens.sum!.models - 1: lens.model++;
      default: return KeyEventResult.ignored;
    }
    return KeyEventResult.handled;
  }

  String get _said {
    final lens = _lens, chosen = lens.chosen, between = lens.between;
    return [
      lens.words,
      if (chosen != null) 'Picked: ${nameOf(chosen, lens.sum!)}',
      if (between != null) '${longWords(between, lens.sum!.unit)} to ${nameOf(lens.second!, lens.sum!)}',
    ].join('. ');
  }

  @override
  Widget build(BuildContext context) {
    final lens = _lens, look = Look.of(context), drawing = lens.drawingIn(look.colours);
    if (lens.trouble != null && lens.solid == null) return Padding(padding: const EdgeInsets.all(Gaps.l), child: Note(sentence(large(lens.trouble!))));
    return Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
      Expanded(child: LayoutBuilder(builder: (context, box) {
        final room = box.biggest;
        WidgetsBinding.instance.addPostFrameCallback((_) => mounted ? lens.lay(room) : null);
        return Semantics(
          container: true, image: true, label: lens.sum?.isAtoms ?? false ? 'The molecule' : 'The shape in space', value: _said,
          hint: 'The arrow keys turn it, with Shift they move it. Plus and minus go closer and further away',
          child: Focus(
            focusNode: _focus, autofocus: true, onKeyEvent: _onKey, onFocusChange: (has) => setState(() => _isRinged = has && HardwareKeyboard.instance.logicalKeysPressed.isNotEmpty),
            child: CustomPaint(
              foregroundPainter: _isRinged ? RingPainter(look.colours.main, round: Shapes.roundPanel, away: -Shapes.focus) : null,
              child: Stack(children: [
                if (drawing != null) Positioned.fill(child: RepaintBoundary(child: CustomPaint(painter: _SpacePainter(lens, look)))),
                if (drawing == null && lens.asks == null) Positioned.fill(child: Center(child: Row(mainAxisSize: MainAxisSize.min, spacing: Gaps.s, children: [
                  Working(colour: look.colours.soft), Text('Reading where everything is…', style: look.words(size: Fonts.calm, colour: look.colours.soft)),
                ]))),
                if (drawing != null && lens.isEmpty) const Positioned.fill(child: Center(child: Note('Nothing of it is left. Show a group again, or more of its height.'))),
                Positioned.fill(child: MouseRegion(
                  cursor: SystemMouseCursors.grab,
                  child: Listener(
                    behavior: HitTestBehavior.opaque, onPointerDown: _onDown, onPointerSignal: _onSignal, onPointerPanZoomStart: (_) => _scale = 1,
                    onPointerPanZoomUpdate: (event) {
                      lens.moves();
                      lens.turning.move(event.localPanDelta);
                      if (event.scale != _scale) _zoom(event.scale / _scale, event.localPosition);
                      _scale = event.scale;
                    },
                  ),
                )),
              ]),
            ),
          ),
        );
      })),
      Padding(padding: const EdgeInsets.fromLTRB(Gaps.m, Gaps.xs, Gaps.m, Gaps.s), child: _Foot(lens)),
    ]);
  }
}

/// What one calls a point that was picked.
String nameOf(Point point, Sum sum) => point.words ?? '${sum.isAtoms ? 'atom' : sum.faces > 0 ? 'corner' : 'point'} ${inGroups(point.id + 1)}';

class _Foot extends StatelessWidget {
  const _Foot(this.lens);
  final SpaceLens lens;

  @override
  Widget build(BuildContext context) {
    final look = Look.of(context), soft = look.words(size: Fonts.small, line: Fonts.lineSmall, colour: look.colours.soft), sum = lens.sum, solid = lens.solid;
    if (sum == null || solid == null) return const SizedBox(height: Fonts.lineSmall);
    final axis = lens.turning.up ?? 2;
    Widget ramp(String from, String to) => Row(mainAxisSize: MainAxisSize.min, spacing: Gaps.s, children: [
      Text(from, style: soft), CustomPaint(size: const Size(96, 9), painter: _RampPainter(look.colours)), Text(to, style: soft),
    ]);
    Widget box(Color colour, String words) => Row(mainAxisSize: MainAxisSize.min, spacing: Gaps.s, children: [
      Container(width: Gaps.s, height: Gaps.s, decoration: BoxDecoration(color: colour, borderRadius: BorderRadius.circular(Shapes.roundBar))), Text(words, style: soft),
    ]);
    return Row(mainAxisAlignment: MainAxisAlignment.spaceBetween, spacing: Gaps.m, children: [
      Flexible(flex: 3, child: switch (lens.tonesBy) {
        'height' => ramp('${'xyz'[axis]} ${numberWords(sum.low.on(axis))}', numberWords(sum.high.on(axis))),
        'measure' when sum.isGuessed => Wrap(spacing: Gaps.m, children: [box(look.colours.seriesOrange, 'less than 70% sure'), ramp('70%', '100% sure')]),
        'measure' => ramp('moves 0', numberWords(lens.mostMeasure)),
        _ => Text('Drag to turn it, with Shift to move it. ${lens.showsRibbons ? 'A click shows the atoms there.' : sum.isAtoms ? 'Near atoms are larger and stronger.' : 'The wheel goes closer.'}', maxLines: 1, overflow: TextOverflow.ellipsis, style: soft),
      }),
      Flexible(flex: 2, child: Text(_shown(sum, solid), textAlign: TextAlign.right, maxLines: 1, overflow: TextOverflow.ellipsis, style: soft)),
    ]);
  }

  String _shown(Sum sum, Solid solid) {
    if (lens.showsRibbons) {
      final parts = lens.partsShown, some = '${inGroups(parts)} ${parts == 1 ? 'part' : 'parts'} of the chains ${parts == 1 ? 'shows' : 'show'}';
      return lens.isCut || lens.hidden.isNotEmpty ? some : 'All ${inGroups(parts)} parts of the chains show';
    }
    final what = solid.hasFaces ? 'faces' : sum.isAtoms ? 'atoms' : 'points', inFile = solid.hasFaces ? sum.faces : sum.points;
    // Of a huge file, some stand for the others already in the core.
    final all = solid.all == sum.kept && !solid.hasFaces ? inFile : solid.all;
    if (lens.isNear && solid.shown == solid.all) return 'All $what here show';
    if (solid.shown < all) return '${inGroups(solid.shown)} of ${inGroups(all)} $what show, closer there are more';
    return lens.isCut || lens.hidden.isNotEmpty ? '${inGroups(solid.shown)} $what show' : 'All $what show';
  }
}

class _RampPainter extends CustomPainter {
  const _RampPainter(this.colours);
  final Colours colours;

  @override
  void paint(Canvas canvas, Size size) {
    final box = Offset.zero & size;
    canvas.drawRRect(RRect.fromRectAndRadius(box, const Radius.circular(Shapes.roundBar)), Paint()
      ..shader = ui.Gradient.linear(box.topLeft, box.topRight, [for (var i = 0; i <= 8; i++) toneOfShare(i / 8, colours)], [for (var i = 0; i <= 8; i++) i / 8]));
  }

  @override
  bool shouldRepaint(_RampPainter old) => old.colours != colours;
}

class _SpacePainter extends CustomPainter {
  _SpacePainter(this.lens, this.look) : super(repaint: Listenable.merge([lens.turning, lens.isMoving]));
  final SpaceLens lens;
  final Look look;

  @override
  void paint(Canvas canvas, Size size) {
    final turning = lens.turning, drawing = lens.shownIn(look.colours);
    if (turning.room.isEmpty || drawing == null) return;
    canvas
      ..save()
      ..clipRect(Offset.zero & size);
    drawing.draw(canvas, turning, look.colours.panel.toARGB32());
    _drawPicked(canvas);
    _drawLong(canvas, size);
    _drawWays(canvas, size);
    canvas.restore();
  }

  void _write(Canvas canvas, String words, Offset at, {Color? colour, bool isMiddle = false}) {
    final letters = TextPainter(text: TextSpan(text: words, style: look.words(size: Fonts.small, line: Fonts.lineSmall, colour: colour)), textDirection: TextDirection.ltr, maxLines: 1)..layout();
    final place = isMiddle ? at - Offset(letters.width / 2, letters.height / 2) : at;
    canvas.drawRRect(
      RRect.fromRectAndRadius(Rect.fromLTWH(place.dx - Gaps.xs, place.dy, letters.width + 2 * Gaps.xs, letters.height), const Radius.circular(Shapes.roundWell)),
      Paint()..color = look.colours.panel.withValues(alpha: 0.88));
    letters
      ..paint(canvas, place)
      ..dispose();
  }

  /// Rings around what is picked, also through what lies before it, and a line between two.
  void _drawPicked(Canvas canvas) {
    final turning = lens.turning, colours = look.colours;
    Paint line(Color colour, double wide) => Paint()
      ..color = colour
      ..style = PaintingStyle.stroke
      ..strokeWidth = wide;
    final seen = [for (final one in [lens.chosen, lens.second]) one == null || one.model != lens.model || lens.isHidden(one) ? null : turning.see(one.at)];
    if (seen case [final one?, final other?]) {
      canvas
        ..drawLine(one.at, other.at, line(colours.panel, 4))
        ..drawLine(one.at, other.at, line(colours.main, 2));
      _write(canvas, longWords(lens.between!, lens.sum!.unit), (one.at + other.at) / 2, isMiddle: true);
    }
    for (final one in seen.nonNulls) {
      final wide = lens.sum!.isAtoms ? (one.scale * (lens.showsAs == As.filled ? 1.3 : 0.5)).clamp(6.0, 60.0) : 6.0;
      canvas
        ..drawCircle(one.at, wide + 1, line(colours.panel, 4))
        ..drawCircle(one.at, wide + 1, line(colours.main, 2));
    }
  }

  /// How long something is that is as far away as the middle.
  void _drawLong(Canvas canvas, Size size) {
    final turning = lens.turning, long = stepFor(120 / turning.scale, 1) / (stepFor(120 / turning.scale, 1) * turning.scale > 200 ? 2 : 1), wide = long * turning.scale;
    final left = Gaps.m, bottom = size.height - Gaps.s;
    final unit = lens.sum!.unit;
    _write(canvas, '${numberWords(long)}${unit == null ? '' : ' $unit'}', Offset(left, bottom - Fonts.lineSmall - 4));
    canvas
      ..drawRect(Rect.fromLTWH(left - 1, bottom - 4, wide + 2, 4), Paint()..color = look.colours.panel)
      ..drawRect(Rect.fromLTWH(left, bottom - 3, wide, 2), Paint()..color = look.colours.text);
  }

  /// Where x, y and z go.
  void _drawWays(Canvas canvas, Size size) {
    const long = 22.0;
    final turn = lens.turning.turn, middle = Offset(size.width - long - Gaps.xl, size.height - long - Gaps.xl);
    final ways = [for (var axis = 0; axis < 3; axis++) (name: 'xyz'[axis], to: Offset(turn[axis], -turn[3 + axis]), near: turn[6 + axis])]..sort((one, other) => one.near.compareTo(other.near));
    for (final (:name, :to, near: _) in ways) {
      canvas.drawLine(middle, middle + to * long, Paint()
        ..color = look.colours.soft
        ..strokeWidth = 1.5
        ..strokeCap = StrokeCap.round);
      _write(canvas, name, middle + to * (long + 9), colour: look.colours.soft, isMiddle: true);
    }
  }

  @override
  bool shouldRepaint(_SpacePainter old) => true;
}
