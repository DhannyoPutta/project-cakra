// One picture: all of it, or one spot of it as large as somebody wants.

import 'dart:math';
import 'dart:ui' as ui;

import 'package:flutter/gestures.dart';
import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';

import '../core/door.dart';
import '../hold.dart';
import '../look/theme.dart';
import '../look/wear.dart';
import '../parts/button.dart';
import '../parts/photo.dart';
import '../parts/scrolled.dart';
import '../state.dart' show inGroups, large, sentence;
import 'around.dart';
import 'lens.dart';

class PictureLens extends Lens {
  PictureLens(this.thing) {
    _load();
  }

  final OneThing thing;
  final _signal = Signal();
  ui.Image? image;

  /// The size that the file has. What is shown can be smaller.
  Size size = Size.zero;
  String? trouble;

  /// Up to that, all points of a picture are kept.
  static const _longest = 8192;

  Future<void> _load() async {
    try {
      final (:step, :result, :name, readAs: _) = thing.thing;
      final bytes = await thing.server.fetchImage(step, result, name, signal: _signal);
      final read = await readPhoto(bytes, longest: _longest);
      if (isGone) return read.image.dispose();
      image = read.image;
      size = read.size;
    } on TooLarge catch (error) {
      trouble = '$error';
    } on Object catch (error) {
      if (_signal.isOver) return;
      trouble = error is Refusal ? sentence(large(wordsOf(error))) : 'This picture is broken.';
    }
    tell();
  }

  /// How many times larger than so that all of it fits, and which point of it is in the middle, from 0 to 1.
  double zoom = 1;
  Offset middle = const Offset(0.5, 0.5);

  static const _most = 64.0;

  void look({double? zoom, Offset? middle}) {
    this.zoom = (zoom ?? this.zoom).clamp(1, _most);
    // Nothing beside the picture has to be seen.
    final edge = 0.5 / this.zoom, to = middle ?? this.middle;
    this.middle = this.zoom == 1 ? const Offset(0.5, 0.5) : Offset(to.dx.clamp(edge, 1 - edge), to.dy.clamp(edge, 1 - edge));
    tell();
  }

  @override
  String get words => size == Size.zero ? 'a picture' : '${inGroups(size.width.round())} x ${inGroups(size.height.round())} points';

  @override
  Widget stage(BuildContext context) => _PictureStage(this);

  @override
  Widget groups(BuildContext context) => sideOf(about: 'What is in it', [
    const SideTitle('How large'),
    SideRow('All of it', many: '', isOn: zoom == 1, onPress: () => look(zoom: 1)),
    for (final times in const [2, 4, 8, 16]) SideRow('$times times larger', many: '', isOn: zoom == times, onPress: () => look(zoom: times.toDouble())),
  ]);

  /// All of it, small, with a box around what shows.
  @override
  Widget overview(BuildContext context) => image == null ? const SizedBox() : Padding(
    padding: const EdgeInsets.all(Gaps.s),
    child: Center(child: AspectRatio(aspectRatio: size.width / size.height, child: _Small(this))),
  );

  @override
  Widget picked(BuildContext context) => sideOf(about: 'Picked: ${thing.called}', [
    Facts([
      Facts.one('name', thing.called), Facts.one('size', sizeWords(thing.about.bytes)),
      if (size != Size.zero) Facts.one('points', words.replaceFirst(' points', '')),
    ]),
  ]);

  @override
  List<Widget> tools(BuildContext context) => [
    SignButton(words: 'Smaller (-)', sign: 'm3 8h10', isLow: true, isOff: zoom <= 1, onPress: () => look(zoom: zoom / 1.5)),
    SignButton(words: 'Larger (+)', sign: Signs.add, isLow: true, isOff: zoom >= _most, onPress: () => look(zoom: zoom * 1.5)),
  ];

  @override
  bool onKey(KeyEvent event) {
    final letter = event.character;
    final next = switch (letter) { '+' || '=' => zoom * 1.5, '-' => zoom / 1.5, '0' => 1.0, _ => null };
    if (next == null) return false;
    look(zoom: next);
    return true;
  }

  @override
  void dispose() {
    _signal.abort();
    image?.dispose();
    super.dispose();
  }
}

/// Where all of the picture is, so that `middle` is in the middle of the room.
Rect _boxOf(PictureLens lens, Size room) {
  final scale = min(room.width / lens.size.width, room.height / lens.size.height) * lens.zoom, size = lens.size * scale;
  Offset at = Offset(room.width / 2 - size.width * lens.middle.dx, room.height / 2 - size.height * lens.middle.dy);
  // One side can still fit while the other one is larger than the room.
  if (size.width <= room.width) at = Offset((room.width - size.width) / 2, at.dy);
  if (size.height <= room.height) at = Offset(at.dx, (room.height - size.height) / 2);
  return at & size;
}

class _PictureStage extends StatefulWidget {
  const _PictureStage(this.lens);
  final PictureLens lens;

  @override
  State<_PictureStage> createState() => _PictureStageState();
}

class _PictureStageState extends State<_PictureStage> {
  final _hold = Hold(), _focus = FocusNode();
  double _scale = 1;

  @override
  void dispose() {
    _hold.dispose();
    _focus.dispose();
    super.dispose();
  }

  /// What is under the pointer stays there.
  void _zoom(double by, Offset at, Size room) {
    final lens = widget.lens, before = _boxOf(lens, room), next = (lens.zoom * by).clamp(1.0, PictureLens._most), grown = next / lens.zoom;
    final point = Offset((at.dx - before.left) / before.width, (at.dy - before.top) / before.height), size = before.size * grown;
    lens.look(zoom: next, middle: Offset(point.dx + (room.width / 2 - at.dx) / size.width, point.dy + (room.height / 2 - at.dy) / size.height));
  }

  void _move(Offset by, Size room) {
    final box = _boxOf(widget.lens, room), middle = widget.lens.middle;
    widget.lens.look(middle: Offset(middle.dx - by.dx / box.width, middle.dy - by.dy / box.height));
  }

  KeyEventResult _onKey(KeyEvent event, Size room) {
    if (event is KeyUpEvent) return KeyEventResult.ignored;
    const far = 60.0;
    final by = switch (event.logicalKey) {
      LogicalKeyboardKey.arrowLeft => const Offset(far, 0), LogicalKeyboardKey.arrowRight => const Offset(-far, 0),
      LogicalKeyboardKey.arrowUp => const Offset(0, far), LogicalKeyboardKey.arrowDown => const Offset(0, -far), _ => null,
    };
    if (by == null) return KeyEventResult.ignored;
    _move(by, room);
    return KeyEventResult.handled;
  }

  @override
  Widget build(BuildContext context) {
    final lens = widget.lens;
    if (lens.trouble case final trouble?) return Padding(padding: const EdgeInsets.all(Gaps.l), child: Note(trouble));
    if (lens.image == null) return const SizedBox();
    return LayoutBuilder(builder: (context, box) {
      final room = box.biggest;
      return Semantics(
        image: true, label: lens.thing.called, value: lens.zoom == 1 ? 'all of it' : '${lens.zoom.toStringAsFixed(1)} times larger',
        child: Focus(
          focusNode: _focus, autofocus: true, onKeyEvent: (_, event) => _onKey(event, room),
          child: MouseRegion(
            cursor: lens.zoom > 1 ? SystemMouseCursors.grab : MouseCursor.defer,
            child: Listener(
              behavior: HitTestBehavior.opaque,
              onPointerDown: (event) {
                _focus.requestFocus();
                var last = event.position;
                _hold.begin(event, move: (move) {
                  _move(move.position - last, room);
                  last = move.position;
                });
              },
              onPointerSignal: (event) {
                if (event is PointerScaleEvent) return _zoom(event.scale, event.localPosition, room);
                if (event is! PointerScrollEvent) return;
                GestureBinding.instance.pointerSignalResolver.register(event, (_) => _zoom(exp(-event.scrollDelta.dy / 400), event.localPosition, room));
              },
              onPointerPanZoomStart: (_) => _scale = 1,
              onPointerPanZoomUpdate: (event) {
                _move(event.localPanDelta, room);
                if (event.scale != _scale) _zoom(event.scale / _scale, event.localPosition, room);
                _scale = event.scale;
              },
              child: CustomPaint(size: Size.infinite, painter: _PicturePainter(lens, isWhole: false, look: Look.of(context))),
            ),
          ),
        ),
      );
    });
  }
}

class _Small extends StatelessWidget {
  const _Small(this.lens);
  final PictureLens lens;

  void _go(Offset at, Size size) => lens.look(middle: Offset(at.dx / size.width, at.dy / size.height));

  @override
  Widget build(BuildContext context) => LayoutBuilder(builder: (context, box) => Listener(
    onPointerDown: (event) => _go(event.localPosition, box.biggest), onPointerMove: (event) => _go(event.localPosition, box.biggest),
    child: Semantics(label: 'All of the picture', child: CustomPaint(size: Size.infinite, painter: _PicturePainter(lens, isWhole: true, look: Look.of(context)))),
  ));
}

class _PicturePainter extends CustomPainter {
  _PicturePainter(this.lens, {required this.isWhole, required this.look}) : super(repaint: lens);
  final PictureLens lens;
  final bool isWhole;
  final Look look;

  @override
  void paint(Canvas canvas, Size size) {
    final image = lens.image;
    if (image == null) return;
    final from = Rect.fromLTWH(0, 0, image.width.toDouble(), image.height.toDouble()), box = isWhole ? Offset.zero & size : _boxOf(lens, size);
    // From very near, somebody wants to see the points themselves.
    final isNear = !isWhole && box.width / image.width >= 4;
    canvas
      ..clipRect(Offset.zero & size)
      ..drawImageRect(image, from, box, Paint()..filterQuality = isNear ? FilterQuality.none : FilterQuality.medium);
    if (!isWhole || lens.zoom == 1) return;
    final side = 1 / lens.zoom;
    canvas.drawRect(
      Rect.fromCenter(center: Offset(lens.middle.dx * size.width, lens.middle.dy * size.height), width: side * size.width, height: side * size.height),
      Paint()
        ..color = look.colours.main
        ..style = PaintingStyle.stroke
        ..strokeWidth = 2,
    );
  }

  @override
  bool shouldRepaint(_PicturePainter old) => old.lens != lens || old.look != look;
}
