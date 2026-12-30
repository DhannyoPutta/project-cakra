// The board: cards on a grid with wires between them, which can be moved, zoomed and dragged.
// Every card is recorded once as a picture and only played again while something moves.

import 'dart:async';
import 'dart:math';
import 'dart:ui' as ui;

import 'package:flutter/gestures.dart';
import 'package:flutter/semantics.dart';
import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';

import 'cards.dart';
import 'look.dart' as look;

class Scene extends ChangeNotifier {
  /// What is left out, to see what costs time.
  static Set<String> without = {};

  List<Card> cards = [];
  List<Wire> wires = [];
  Map<String, Card> byName = {};
  Map<String, Offset> places = {};
  Sight view = const Sight(Offset.zero, 1);
  Size size = Size.zero;
  String? chosen, held;
  Offset heldAt = Offset.zero;
  bool isSimple = false, showsAll = true;
  Timer? _still;

  final _faces = <Card, (ui.Picture, ui.Picture)>{};
  /// Each card as an image, for while somebody zooms: letters of another size in every frame take
  /// too long. As soon as the zoom rests, the letters are sharp again.
  final _images = <Card, (ui.Image, ui.Image)>{};
  bool _isMaking = false;
  bool _isZooming = false;
  Map<Wire, Lane> _lanes = {};
  Map<Wire, Detour> _detours = {};
  final _ways = <Wire, Path>{};

  void show(List<Card> cards, List<Wire> wires, Map<String, Offset> places) {
    final old = byName;
    this.cards = cards;
    this.wires = wires;
    this.places = places;
    byName = {for (final card in cards) card.name: card};
    for (final card in old.values.where((card) => byName[card.name] != card)) {
      final faces = _faces.remove(card);
      faces?.$1.dispose();
      faces?.$2.dispose();
      final images = _images.remove(card);
      images?.$1.dispose();
      images?.$2.dispose();
    }
    if (showsAll) seeAll();
    _findWays();
    notifyListeners();
    _makeImages();
  }

  /// One after the other and not in a frame, so that nobody waits for them.
  Future<void> _makeImages() async {
    if (_isMaking || without.contains('images')) return;
    _isMaking = true;
    for (Card? card; (card = cards.where((card) => !_images.containsKey(card)).firstOrNull) != null;) {
      final faces = _facesOf(card!), wide = card.size.width.ceil(), high = card.size.height.ceil();
      final both = await Future.wait([faces.$1.toImage(wide, high), faces.$2.toImage(wide, high)]);
      final made = (both[0], both[1]);
      if (byName[card.name] == card) {
        _images[card] = made;
      } else {
        made.$1.dispose();
        made.$2.dispose();
      }
    }
    _isMaking = false;
  }

  Rect boxOf(Card card) => places[card.name]! & card.size;

  void seeAll() {
    showsAll = true;
    if (size.isEmpty || cards.isEmpty) return;
    view = Sight.showingAll(cards.map(boxOf), size);
    isSimple = view.isSimple;
  }

  void resized(Size now) {
    if (now == size) return;
    size = now;
    if (showsAll) seeAll();
  }

  void see(Sight now) {
    showsAll = false;
    if (now.zoom != view.zoom) _isZooming = true;
    view = now;
    _still?.cancel();
    // While somebody zooms, the cards stay as they are.
    _still = Timer(const Duration(milliseconds: 150), () {
      if (isSimple == view.isSimple && !_isZooming) return;
      _isZooming = false;
      isSimple = view.isSimple;
      notifyListeners();
    });
    notifyListeners();
  }

  void _findWays() {
    _lanes = lanesOf(wires, byName);
    _detours = {};
    _ways.clear();
    final boxes = {for (final card in cards) card.name: boxOf(card)};
    for (final wire in wires) {
      final ends = _endsOf(wire);
      if (ends == null) continue;
      final others = boxes.entries.where((box) => box.key != wire.from && box.key != wire.to).map((box) => box.value);
      final detour = detourOf(ends.$1, ends.$2, others, _lanes[wire]);
      if (detour != null) _detours[wire] = detour;
      _ways[wire] = wayOf(pointsOf(ends.$1, ends.$2, detour, _lanes[wire]));
    }
  }

  Offset _placeOf(String name) => name == held ? heldAt : places[name]!;

  (Offset, Offset)? _endsOf(Wire wire) {
    final (from, to) = (byName[wire.from], byName[wire.to]);
    if (from == null || to == null) return null;
    return (resultPoint(from, _placeOf(wire.from), wire.result), inputPoint(to, _placeOf(wire.to), wire.input));
  }

  Card? cardAt(Offset window) {
    final at = view.toBoard(window);
    return cards.lastWhereOrNull((card) => boxOf(card).contains(at));
  }

  void choose(String? name) {
    chosen = name;
    notifyListeners();
  }

  void drag(String name, Offset at) {
    held = name;
    heldAt = at;
    notifyListeners();
  }

  void drop() {
    final name = held;
    if (name == null) return;
    held = null;
    places[name] = Offset((heldAt.dx / square).round() * square, (heldAt.dy / square).round() * square);
    _findWays();
    notifyListeners();
  }

  (ui.Picture, ui.Picture) _facesOf(Card card) => _faces[card] ??= (_record(card, _drawWhole), _record(card, _drawSimple));

  void paint(Canvas canvas) {
    canvas.clipRect(Offset.zero & size);
    canvas.drawColor(look.panel, BlendMode.src);
    if (!without.contains('grid')) _drawGrid(canvas);
    canvas.save();
    canvas.translate(view.at.dx, view.at.dy);
    canvas.scale(view.zoom);
    final seen = Rect.fromPoints(view.toBoard(Offset.zero), view.toBoard(size.bottomRight(Offset.zero)));
    bool moves(Wire wire) => held != null && (wire.from == held || wire.to == held);
    final calm = Paint()..style = PaintingStyle.stroke..strokeWidth = 2..color = look.wire;
    for (final MapEntry(key: wire, value: way) in without.contains('wires') ? <MapEntry<Wire, Path>>[] : _ways.entries) {
      if (moves(wire) || !way.getBounds().inflate(5).overlaps(seen)) continue;
      canvas.drawPath(way, _paintOf(wire, calm));
    }
    for (final wire in wires.where(moves)) {
      final (from, to) = _endsOf(wire)!;
      canvas.drawPath(wayOf(pointsOf(from, to, null, _lanes[wire])), _paintOf(wire, calm));
    }
    for (final card in cards) {
      if (!without.contains('cards') && card.name != held && boxOf(card).overlaps(seen)) _drawCard(canvas, card, places[card.name]!);
    }
    if (held != null) _drawCard(canvas, byName[held]!, heldAt);
    canvas.restore();
  }

  Paint _paintOf(Wire wire, Paint calm) {
    if (chosen == null) return calm;
    final isOn = wire.from == chosen || wire.to == chosen;
    return Paint()
      ..style = PaintingStyle.stroke
      ..strokeWidth = 2
      ..color = isOn ? look.mainBlue : look.wire.withValues(alpha: 0.2);
  }

  void _drawCard(Canvas canvas, Card card, Offset at) {
    canvas.save();
    canvas.translate(at.dx, at.dy);
    final faces = _facesOf(card);
    final images = _isZooming && view.zoom <= 1 ? _images[card] : null;
    if (images != null) {
      canvas.drawImage(isSimple ? images.$2 : images.$1, Offset.zero, Paint()..filterQuality = FilterQuality.medium);
    } else {
      canvas.drawPicture(isSimple ? faces.$2 : faces.$1);
    }
    if (chosen == card.name) _frame(canvas, card.size, 2, look.mainBlue);
    canvas.restore();
  }

  void _drawGrid(Canvas canvas) {
    final step = square * view.zoom;
    void lines(double step, Color colour) {
      final points = <Offset>[];
      for (var x = view.at.dx % step; x < size.width; x += step) {
        points..add(Offset(x.floor() + 0.5, 0))..add(Offset(x.floor() + 0.5, size.height));
      }
      for (var y = view.at.dy % step; y < size.height; y += step) {
        points..add(Offset(0, y.floor() + 0.5))..add(Offset(size.width, y.floor() + 0.5));
      }
      canvas.drawPoints(ui.PointMode.lines, points, Paint()..color = colour..strokeWidth = 1);
    }

    if (step >= square / 2) lines(step, look.gridFine);
    lines(5 * step, look.gridStrong);
  }
}


extension<T> on List<T> {
  T? lastWhereOrNull(bool Function(T) test) {
    for (final one in reversed) {
      if (test(one)) return one;
    }
    return null;
  }
}

ui.Picture _record(Card card, void Function(Canvas, Card) draw) {
  final recorder = ui.PictureRecorder();
  final canvas = Canvas(recorder);
  canvas.drawRRect(RRect.fromRectAndRadius(Offset.zero & card.size, const Radius.circular(6)), Paint()..color = look.card);
  draw(canvas, card);
  if (card.footTone == 'extreme') {
    _frame(canvas, card.size, 2, look.tones['extreme']!);
  } else {
    _frame(canvas, card.size, 1, look.edge);
  }
  return recorder.endRecording();
}

/// Inside, so that the size stays a whole number of squares.
void _frame(Canvas canvas, Size size, double wide, Color colour) => canvas.drawRRect(
  RRect.fromRectAndRadius((Offset.zero & size).deflate(wide / 2), Radius.circular(6 - wide / 2)),
  Paint()..style = PaintingStyle.stroke..strokeWidth = wide..color = colour,
);

TextPainter _text(String text, double size, Color colour, {bool isCode = false, bool isStrong = false, double room = double.infinity}) => TextPainter(
  text: TextSpan(
    text: text,
    style: TextStyle(
      fontFamily: isCode ? look.code : look.words, fontFamilyFallback: isCode ? look.otherCode : null,
      fontSize: size, color: colour, fontWeight: isStrong ? FontWeight.w600 : FontWeight.w400,
    ),
  ),
  textDirection: TextDirection.ltr, maxLines: 1, ellipsis: '…',
)..layout(maxWidth: max(0, room));

/// `middle` is where the middle of the line is, from the top of the card.
double _put(Canvas canvas, TextPainter text, double x, double middle, {bool isRight = false}) {
  if (Scene.without.contains('text')) return text.width;
  text.paint(canvas, Offset(isRight ? x - text.width : x, middle - text.height / 2));
  return text.width;
}

void _drawWhole(Canvas canvas, Card card) {
  final Size(:width, :height) = card.size;
  var used = 0.0;
  if (card.grade != null) used = _put(canvas, _text(card.grade!, 12.5, look.tones[card.tone]!), width - 11, 17, isRight: true) + 8;
  _put(canvas, _text(card.name, 13.5, look.text, isStrong: true, room: width - 22 - used), 11, 17);
  used = card.growth == null ? 0 : _put(canvas, _text(card.growth!, 12.5, look.text, isCode: true), width - 11, 35, isRight: true) + 8;
  _put(canvas, _text(card.kind, 12.5, look.soft, room: width - 22 - used), 11, 35);

  final ports = [for (final port in card.inputs) (port, 0.0), for (final port in card.results) (port, width)];
  for (final (index, (port, x)) in ports.indexed) {
    final y = card.heightOf(index);
    _put(canvas, _text(port.name, 12.5, look.text, isCode: true, room: width - 26), x == 0 ? 13 : width - 13, y, isRight: x > 0);
    _drawPort(canvas, port.shape, Offset(x - 7, y - 7));
  }
  final line = Paint()..color = look.edge..strokeWidth = 1;
  if (card.topOfFold case final top?) {
    canvas.drawLine(Offset(1, top + 0.5), Offset(width - 1, top + 0.5), line);
    _put(canvas, _text(foldWords(card.settings), 12.5, look.soft), 28, top + 15);
    if (card.changed > 0) _put(canvas, _text('${card.changed} changed', 12.5, look.text), width - 11, top + 15, isRight: true);
    final sign = Path()..moveTo(15.1, top + 12.4)..relativeLineTo(3.1, 3.1)..relativeLineTo(-3.1, 3.1);
    canvas.drawPath(sign, Paint()..style = PaintingStyle.stroke..strokeWidth = 1.3..color = look.soft);
  }
  if (card.value != null || card.hasPicture) {
    final high = card.heightOfLook - (card.hasPicture ? 6 : 2);
    final box = Rect.fromLTWH(10, height - 33 - high, width - 20, high);
    canvas.drawRRect(RRect.fromRectAndRadius(box, const Radius.circular(3)), Paint()..color = look.well);
    if (card.value != null) {
      final value = _text(card.value!, 16, look.text.withValues(alpha: card.isOld ? 0.5 : 1), isStrong: true, room: box.width);
      _put(canvas, value, box.center.dx - value.width / 2, box.center.dy);
    } else if (card.picture case final picture?) {
      final from = Size(picture.width.toDouble(), picture.height.toDouble());
      final fit = applyBoxFit(BoxFit.contain, from, box.size);
      canvas.drawImageRect(
        picture, Offset.zero & from, Alignment.center.inscribe(fit.destination, box),
        Paint()..filterQuality = FilterQuality.medium..color = Color.fromRGBO(0, 0, 0, card.isOld ? 0.5 : 1),
      );
    }
  }
  canvas.drawLine(Offset(1, height - 26.5), Offset(width - 1, height - 26.5), line);
  used = card.work == null ? 0 : _put(canvas, _text(card.work!, 12.5, card.isGuess ? look.tones['note']! : look.soft), width - 11, height - 13, isRight: true) + 8;
  var x = 11.0;
  if (card.mark != '') x += _put(canvas, _text(card.mark, 12.5, look.tones[card.footTone]!), x, height - 13) + 4;
  final words = card.seconds == null ? card.foot : '${card.foot} ${card.seconds!.toStringAsFixed(1)} s';
  _put(canvas, _text(words, 12.5, card.mark == '' ? look.tones[card.footTone] ?? look.soft : look.soft, room: width - 11 - x - used), x, height - 13);
}

void _drawPort(Canvas canvas, String shape, Offset at) {
  final blue = Paint()..color = look.mainBlue;
  switch (shape) {
    case 'table':
      canvas.drawRect(Rect.fromLTWH(at.dx + 1.5, at.dy + 2, 11, 10), blue);
      final cut = Paint()..color = look.card..strokeWidth = 1;
      canvas.drawLine(at + const Offset(1.5, 6), at + const Offset(12.5, 6), cut);
      canvas.drawLine(at + const Offset(5.5, 6), at + const Offset(5.5, 12), cut);
    case 'value':
      canvas.drawCircle(at + const Offset(7, 7), 4.4, blue);
    default:
      canvas.drawPath(Path()..addPolygon([for (final (x, y) in [(2.6, 1.3), (8.3, 1.3), (11.4, 4.4), (11.4, 12.7), (2.6, 12.7)]) at + Offset(x, y)], true), blue);
  }
}

/// Far away, only a few large words can be read.
void _drawSimple(Canvas canvas, Card card) {
  final Size(:width, :height) = card.size;
  final room = width - 16;
  final large = max(24.0, min(38.0, (room / (0.6 * card.name.length)).floorToDouble()));
  final name = _text(card.name, large, look.text, isStrong: true, room: room);
  final grade = card.grade == null ? null : _text(card.grade!, min(28.0, (room / (0.56 * card.grade!.length)).floorToDouble()), look.tones[card.tone]!, room: room);
  final all = name.height + (grade?.height ?? 0);
  name.paint(canvas, Offset((width - name.width) / 2, (height - all) / 2));
  grade?.paint(canvas, Offset((width - grade.width) / 2, (height - all) / 2 + name.height));
}

class _ScenePainter extends CustomPainter {
  _ScenePainter(this.scene) : super(repaint: scene);
  final Scene scene;

  @override
  void paint(Canvas canvas, Size size) => scene.paint(canvas);

  @override
  bool shouldRepaint(_ScenePainter old) => old.scene != scene;

  @override
  SemanticsBuilderCallback get semanticsBuilder => (size) => [
    for (final card in scene.cards)
      CustomPainterSemantics(
        rect: MatrixUtils.transformRect(
          Matrix4.identity()..translateByDouble(scene.view.at.dx, scene.view.at.dy, 0, 1)..scaleByDouble(scene.view.zoom, scene.view.zoom, 1, 1),
          scene.boxOf(card),
        ),
        properties: SemanticsProperties(
          label: '${card.name}, ${card.kind}, ${card.grade ?? ''}, ${card.foot}', button: true, selected: card.name == scene.chosen,
          textDirection: TextDirection.ltr, onTap: () => scene.choose(card.name),
        ),
      ),
  ];

  @override
  bool shouldRebuildSemantics(_ScenePainter old) => true;
}

/// Takes the mouse, the wheel and two fingers.
class BoardView extends StatefulWidget {
  const BoardView(this.scene, {super.key, this.onChoose});
  final Scene scene;
  final void Function(String name)? onChoose;

  @override
  State<BoardView> createState() => _BoardViewState();
}

class _BoardViewState extends State<BoardView> {
  Offset? _start, _last, _grip;
  String? _name;
  bool _isDrag = false;
  double _scale = 1;

  Scene get scene => widget.scene;

  void _down(PointerDownEvent event) {
    final card = event.buttons == kPrimaryButton ? scene.cardAt(event.localPosition) : null;
    _start = _last = event.localPosition;
    _name = card?.name;
    _grip = card == null ? null : scene.view.toBoard(event.localPosition) - scene.places[card.name]!;
    _isDrag = false;
  }

  void _move(PointerMoveEvent event) {
    if (_start == null) return;
    final at = event.localPosition;
    if (!_isDrag && (at - _start!).distance < 4) return;
    _isDrag = true;
    if (_name != null) {
      scene.drag(_name!, scene.view.toBoard(at) - _grip!);
    } else {
      scene.see(scene.view.moved(at - _last!));
    }
    _last = at;
  }

  void _up(PointerEvent event) {
    if (_isDrag) {
      scene.drop();
    } else if (_name != null) {
      scene.choose(_name);
      widget.onChoose?.call(_name!);
    }
    _start = null;
  }

  void _signal(PointerSignalEvent event) {
    final at = event.localPosition;
    if (event is PointerScaleEvent) return scene.see(scene.view.zoomed(event.scale, at));
    if (event is! PointerScrollEvent) return;
    final by = event.scrollDelta;
    if (HardwareKeyboard.instance.isControlPressed) return scene.see(scene.view.zoomed(exp(-by.dy / 100), at));
    // The wheel of a mouse zooms, two fingers move.
    if (event.kind == PointerDeviceKind.mouse && by.dx == 0) return scene.see(scene.view.zoomed(by.dy < 0 ? 1.2 : 1 / 1.2, at));
    scene.see(scene.view.moved(-by));
  }

  @override
  Widget build(BuildContext context) => LayoutBuilder(
    builder: (context, room) {
      scene.resized(room.biggest);
      return MouseRegion(
        cursor: SystemMouseCursors.grab,
        child: Listener(
          behavior: HitTestBehavior.opaque,
          onPointerDown: _down, onPointerMove: _move, onPointerUp: _up, onPointerCancel: _up, onPointerSignal: _signal,
          onPointerPanZoomStart: (_) => _scale = 1,
          onPointerPanZoomUpdate: (event) {
            scene.see(scene.view.moved(event.localPanDelta).zoomed(event.scale / _scale, event.localPosition));
            _scale = event.scale;
          },
          child: RepaintBoundary(child: CustomPaint(size: Size.infinite, painter: _ScenePainter(scene))),
        ),
      );
    },
  );
}
