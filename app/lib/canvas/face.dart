// How a card looks. Each is drawn once, and only played again while the board moves. Far away it
// shows only a few large words, because the small ones cannot be read.
//
// What changes while one looks at it is not in here: the frame around a card and the card behind
// it (`world.dart`), and how long a step runs (`drawClock`).

import 'dart:async';
import 'dart:math';
import 'dart:ui' as ui;

import 'package:flutter/painting.dart';

import '../knobs/knobs.dart';
import '../look/path.dart';
import '../look/theme.dart' hide arrow;
import '../look/wear.dart';
import '../state.dart' show Knob;
import 'cards.dart';

/// Half the side of the square of a sign for a connection point.
const _half = 7.0;

/// Between the edge of a card and its words.
const _side = 11.0, _besidePort = 13.0, _between = 8.0;

/// So much wider than its room a text may be. The page has words that are a little wider too.
const _slack = 1.5;

/// Far away, a card shows at less than half of its size, so the picture for that needs no more.
const _farScale = 0.5;

/// One line of text, or a few.
TextPainter layText(String text, TextStyle style, {double room = double.infinity, int lines = 1, TextAlign align = TextAlign.left}) {
  final painter = TextPainter(text: TextSpan(text: text, style: style), textDirection: TextDirection.ltr, maxLines: lines, ellipsis: '…', textAlign: align);
  if (lines > 1 || align != TextAlign.left) return painter..layout(minWidth: align == TextAlign.left ? 0 : room, maxWidth: room);
  painter.layout();
  // Only what is really too long is cut.
  if (painter.width > room + _slack) painter.layout(maxWidth: max(0, room));
  return painter;
}

/// Writes on a drawing and forgets the texts afterwards. Gives how wide each of them is.
class _Pen {
  _Pen(this.canvas, this.look);
  final Canvas canvas;
  final Look look;

  double left(String text, TextStyle style, double x, double top, {double room = double.infinity}) => _put(layText(text, style, room: room), (_) => x, top);
  double right(String text, TextStyle style, double x, double top, {double room = double.infinity}) => _put(layText(text, style, room: room), (wide) => x - wide, top);
  double middle(String text, TextStyle style, double x, double top, {double room = double.infinity}) => _put(layText(text, style, room: room), (wide) => x - wide / 2, top);

  double _put(TextPainter text, double Function(double wide) x, double top) {
    final wide = text.width;
    text
      ..paint(canvas, Offset(x(wide), top))
      ..dispose();
    return wide;
  }

  void box(Rect box, Color colour, double round, {Color? edge}) {
    final shape = RRect.fromRectAndRadius(box, Radius.circular(round));
    canvas.drawRRect(shape, Paint()..color = colour);
    if (edge != null) frame(canvas, box, Shapes.line, edge, round: round);
  }
}

/// A line around a box, on its inner side, so that the size stays a whole number of squares.
void frame(Canvas canvas, Rect box, double wide, Color colour, {double round = Shapes.round}) => canvas.drawRRect(
  RRect.fromRectAndRadius(box.deflate(wide / 2), Radius.circular(max(0, round - wide / 2))),
  Paint()
    ..color = colour
    ..style = PaintingStyle.stroke
    ..strokeWidth = wide,
);

/// A connection point. Its middle is where a wire ends.
void drawPoint(Canvas canvas, String shape, Offset at, Look look) {
  final (:solid, :line) = icons[shape]!;
  canvas
    ..save()
    ..translate(at.dx - _half, at.dy - _half)
    ..drawPath(pathOf(solid), Paint()..color = look.colours.main);
  if (line.isNotEmpty) {
    canvas.drawPath(
      pathOf(line),
      Paint()
        ..color = look.colours.card
        ..style = PaintingStyle.stroke
        ..strokeWidth = Shapes.line,
    );
  }
  canvas.restore();
}

const _signs = {'less': Signs.less, 'greater': Signs.greater, 'hide': Signs.hide, 'open': Signs.hide, 'folded': Signs.forward, 'tick': Signs.tick};

void _drawSign(Canvas canvas, CardSign sign, Look look, {Color? colour}) {
  const scale = signSize / 16;
  final isSolid = sign.kind == 'less' || sign.kind == 'greater', isFold = sign.kind == 'open' || sign.kind == 'folded', colours = look.colours;
  canvas
    ..save()
    ..translate(sign.x, sign.y)
    ..scale(scale)
    ..drawPath(
      pathOf(_signs[sign.kind]!),
      Paint()
        ..color = colour ?? (sign.kind == 'tick' ? colours.onMain : sign.isChanged && !isSolid ? colours.text : colours.soft)
        ..style = isSolid ? PaintingStyle.fill : PaintingStyle.stroke
        ..strokeWidth = (isFold ? Shapes.lineSign : Shapes.lineSignSmall) / scale,
    )
    ..restore();
}

/// The words of the line that opens the settings.
void _drawFold(_Pen pen, Card card, double top, Color colour) {
  final look = pen.look, words = look.words(size: Fonts.small, line: 29, colour: colour);
  pen
    ..left(foldWords(card.knobs), words, 29, top)
    ..right(changedWords(card.knobs.where((knob) => knob.isSet).length), words.copyWith(color: look.colours.text), card.size.width - _side, top);
}

/// That line under the pointer, over the calm one.
void drawFoldOver(Canvas canvas, Card card, Look look) {
  if (foldOf(card) case (:final top, :final height)?) {
    final colours = look.colours, box = Rect.fromLTWH(1, top + 1, card.size.width - 2, height - 1);
    canvas
      ..drawRect(box, Paint()..color = colours.card)
      ..drawRect(box, Paint()..color = colours.hover);
    _drawFold(_Pen(canvas, look), card, top + 1, colours.text);
    _drawSign(canvas, signsOf(card).first, look, colour: colours.text);
  }
}

/// All words of a card up close, and what else is on it. `picture` is that of its result.
void drawFace(Canvas canvas, Card card, Look look, ui.Image? picture) {
  final pen = _Pen(canvas, look), colours = look.colours;
  final Size(:width, :height) = card.size;
  final small = look.words(size: Fonts.small, line: Fonts.lineSmall), soft = small.copyWith(color: colours.soft);
  final Card(:name, :kind, :grade, :growth, :mark, look: result) = card;
  final right = width - _side;

  if (mark != null) {
    final around = (Offset.zero & card.size).inflate(8), note = look.canvas.note;
    frame(canvas, around, Shapes.lineSign, note, round: Shapes.roundPanel);
    pen.left(mark, small.copyWith(color: note), around.left + Shapes.lineSign, around.top + Shapes.lineSign - Fonts.lineSmall, room: around.width - 2 * Shapes.lineSign);
  }

  // The grade stands on the same line as the name, which has larger letters.
  final word = grade == null ? null : layText(grade.word, small.copyWith(color: look.tone(grade.tone)));
  final title = layText(name, look.words(size: Fonts.name, weight: Fonts.strong, line: Fonts.lineSmall), room: right - _side - (word == null ? 0 : word.width + _between));
  title.paint(canvas, const Offset(_side, 8));
  if (word != null) {
    double line(TextPainter text) => text.computeDistanceToActualBaseline(TextBaseline.alphabetic);
    word
      ..paint(canvas, Offset(right - word.width, 8 + line(title) - line(word)))
      ..dispose();
  }
  title.dispose();

  final lineKind = soft.copyWith(height: 16 / Fonts.small);
  final grows = growth == null || growth.isEmpty ? 0.0 : pen.right(growth, look.words(size: Fonts.small, line: 16, isCode: true), right, 27) + _between;
  pen.left(kind, lineKind, _side, 27, room: right - _side - grows);

  final code = look.words(size: Fonts.point, line: Fonts.line, isCode: true);
  for (final (index, port) in [...card.inputs, ...card.results].indexed) {
    final isInput = index < card.inputs.length, y = heightOf(index);
    const room = 2 * _besidePort;
    isInput ? pen.left(port.name, code, _besidePort, y - 10, room: width - room) : pen.right(port.name, code, width - _besidePort, y - 10, room: width - room);
    drawPoint(canvas, port.shape, Offset(isInput ? 0 : width, y), look);
  }

  final line = Paint()..color = colours.edge;
  if (foldOf(card) case (:final top, height: _)?) {
    canvas.drawRect(Rect.fromLTWH(1, top, width - 2, Shapes.line), line);
    _drawFold(pen, card, top + 1, colours.soft);
    if (card.isOpen) _drawKnobs(pen, card, soft);
    for (final sign in signsOf(card)) {
      _drawSign(canvas, sign, look);
    }
  }

  if (result != null) {
    final own = heightOfLook(result) - (result.isPicture ? 6 : 2), box = Rect.fromLTWH(10, height - 33 - own, width - 20, own), strength = result.isOld ? 0.5 : 1.0;
    pen.box(box, colours.well.withValues(alpha: strength), Shapes.roundWell);
    if (result.value case final value?) {
      final large = look.words(size: Fonts.look, weight: Fonts.strong, line: 38, colour: colours.text.withValues(alpha: strength));
      pen.middle(value, large, box.center.dx, box.top, room: box.width);
    } else if (picture != null) {
      final from = Size(picture.width.toDouble(), picture.height.toDouble()), fit = applyBoxFit(BoxFit.contain, from, box.size);
      canvas
        ..save()
        ..clipRRect(RRect.fromRectAndRadius(box, const Radius.circular(Shapes.roundWell)))
        ..drawImageRect(
          picture, Offset.zero & from, Alignment.center.inscribe(fit.destination, box),
          Paint()
            ..filterQuality = FilterQuality.medium
            ..color = Color.fromRGBO(0, 0, 0, strength),
        )
        ..restore();
    }
  }

  canvas.drawRect(Rect.fromLTWH(1, height - 27, width - 2, Shapes.line), line);
  final foot = soft.copyWith(height: 26 / Fonts.small);
  if (card.foot.seconds == null) {
    final top = height - 26;
    final (:mark, :tone, :text, seconds: _) = card.foot;
    final used = !hasRoom(card) ? 0.0 : pen.right(card.work!.text, card.work!.isGuess ? foot.copyWith(color: colours.note) : foot, right, top) + _between;
    var x = _side;
    if (mark.isNotEmpty) x += pen.left('$mark ', foot.copyWith(color: look.tone(tone)), x, top);
    pen.left(text, mark.isEmpty && tone != null ? foot.copyWith(color: look.tone(tone)) : foot, x, top, room: right - x - used);
  }
}

const _wheel = '⠋⠙⠹⠸⠼⠴⠦⠧⠇⠏';

/// How often the sign of a running step turns.
const turn = Duration(milliseconds: 100);

/// The last line of a card while its step runs. `seconds` is for how long. It is drawn again and
/// again, and the rest of the card is not.
void drawClock(Canvas canvas, Card card, Look look, double seconds) {
  final Size(:width, :height) = card.size;
  final Foot(:tone, :text) = card.foot;
  final pen = _Pen(canvas, look), top = height - 26;
  final foot = look.words(size: Fonts.small, line: 26, colour: look.colours.soft), work = card.work;
  final used = !hasRoom(card) ? 0.0 : pen.right(work!.text, work.isGuess ? foot.copyWith(color: look.colours.note) : foot, width - _side, top) + _between;
  final sign = _wheel[(seconds * 1000 / turn.inMilliseconds).floor() % _wheel.length];
  // Every number is as wide as the others, so that the text does not shake.
  final own = foot.copyWith(color: look.tone(tone), fontFeatures: const [FontFeature.tabularFigures()]);
  final x = _side + pen.left('$sign ', own, _side, top);
  pen.left('$text ${clockOf(seconds)}', own, x, top, room: width - _side - x - used);
}

/// What can be changed about a step, as a drawing. The real fields lie exactly above it while the
/// pointer is there.
void _drawKnobs(_Pen pen, Card card, TextStyle soft) {
  final (:shown, :more) = shownOf(card.knobs);
  final colours = pen.look.colours, width = card.size.width - 2 * besideKnobs;
  var top = topOfKnobs(card);
  for (final knob in shown) {
    final box = Rect.fromLTWH(besideKnobs, top, width, knobHeight), wide = widthOfKnob(knob);
    pen.box(box, colours.well, Shapes.round, edge: colours.edge);
    final style = pen.look.words(size: Fonts.point, line: Fonts.line, isCode: true, colour: knob.isSet ? colours.text : colours.soft);
    // Within the edge, and then as wide as `widthOfKnob` says.
    final value = Rect.fromLTWH(box.right - 2 - wide, top, wide, knobHeight), y = top + 5;
    pen.left(knob.name, style, box.left + 10, y, room: value.left - 6 - box.left - 10);
    _drawValue(pen, knob, value, style, y);
    top += knobHeight + betweenKnobs;
  }
  if (more > 0) pen.left('$more more', soft.copyWith(height: 24 / Fonts.small), 2 * besideKnobs, top - betweenKnobs);
}

/// The side of the box to tick, and what lies beside the words of each kind.
const _tick = 15.0, _besideTick = 6.0, _besideArrows = 25.0, _besideText = 3.0, _besideMenu = 22.0;

void _drawValue(_Pen pen, Knob knob, Rect box, TextStyle style, double y) {
  final words = knob.value ?? noValue;
  switch (knob.takes) {
    case 'switch':
      final tick = Rect.fromLTWH(box.right - _besideTick - _tick, box.center.dy - _tick / 2, _tick, _tick), isOn = knob.value == 'true', colours = pen.look.colours;
      pen
        ..right(knob.value == null ? noValue : wordOf(knob.value), style, tick.left - _between, y)
        ..box(tick, isOn ? colours.main : colours.card, Shapes.roundWell, edge: isOn ? colours.main : colours.tagEdge);
    case 'one_of':
      pen.right(words, style, box.right - _besideMenu, y, room: box.width - _besideMenu - 4);
    default:
      // A field has room for its cursor behind the number.
      final isText = knob.takes == 'text';
      pen.middle(words, style, box.center.dx - (isText ? 0 : 1), y, room: box.width - 2 * (isText ? _besideText : _besideArrows));
  }
}

/// The few words far away: its name, and how heavy it is or that it has a mistake.
void drawFar(Canvas canvas, Card card, Look look) {
  final (:name, :word, isLong: _) = simpleOf(card, simple);
  final Size(:width, :height) = card.size;
  final room = width - 2 * _between;
  if (card.mark != null) frame(canvas, (Offset.zero & card.size).inflate(8), Shapes.lineSign, look.canvas.note, round: Shapes.roundPanel);
  TextStyle style(double size, Color colour, [FontWeight weight = Fonts.plain]) => look.words(size: size, line: simpleLine * size, colour: colour, weight: weight);
  final texts = [
    layText(card.name, style(name, look.colours.text, Fonts.strong), room: room),
    if (card.isWrong)
      layText(hasMistake, style(word, look.colours.wrong), room: room, lines: 2, align: TextAlign.center)
    else if (card.grade case (word: final said, :final tone)?)
      layText(said, style(word, look.tone(tone)), room: room),
  ];
  var top = (height - texts.fold(0.0, (all, text) => all + text.height)) / 2;
  for (final text in texts) {
    text.paint(canvas, Offset((width - text.width) / 2, top));
    top += text.height;
    text.dispose();
  }
}

/// The drawings of one card. The images are for while somebody zooms: letters of another size in
/// every frame take too long. As soon as the zoom rests, the letters are sharp again.
class Face {
  Face._(Card card, Look look, ui.Image? picture)
    : near = _record((canvas) => drawFace(canvas, card, look, picture)), far = _record((canvas) => drawFar(canvas, card, look));

  final ui.Picture near, far;
  ui.Image? nearImage, farImage;
  bool _isGone = false;

  static ui.Picture _record(void Function(Canvas canvas) draw) {
    final recorder = ui.PictureRecorder();
    draw(Canvas(recorder));
    return recorder.endRecording();
  }

  /// The images show what is a little beside the card too, such as its connection points.
  static const beside = 34.0;

  bool _isAsked = false;

  Future<void> _makeImages(Size size) async {
    _isAsked = true;
    Future<ui.Image> image(ui.Picture picture, double scale) {
      final moved = _record((canvas) => canvas
        ..scale(scale)
        ..translate(beside, beside)
        ..drawPicture(picture));
      return moved.toImage(((size.width + 2 * beside) * scale).ceil(), ((size.height + 2 * beside) * scale).ceil()).whenComplete(moved.dispose);
    }

    final [one, other] = await Future.wait([image(near, 1), image(far, _farScale)]);
    if (_isGone) return [one, other].forEach(_drop);
    nearImage = one;
    farImage = other;
  }

  static void _drop(ui.Image? image) => image?.dispose();

  void draw(Canvas canvas, {required bool isFar, required bool isZooming}) {
    final image = isZooming ? (isFar ? farImage : nearImage) : null;
    if (image == null) return canvas.drawPicture(isFar ? far : near);
    final scale = isFar ? _farScale : 1.0, from = Offset.zero & Size(image.width.toDouble(), image.height.toDouble());
    canvas.drawImageRect(image, from, const Offset(-beside, -beside) & from.size / scale, Paint()..filterQuality = FilterQuality.medium);
  }

  void dispose() {
    _isGone = true;
    near.dispose();
    far.dispose();
    _drop(nearImage);
    _drop(farImage);
  }
}

/// The drawings of all cards. One is kept as long as its card says the same.
class Faces {
  final _all = <Card, Face>{};
  List<Card> _cards = const [];
  Look? _look;
  Map<String, ui.Image> _pictures = const {};
  Timer? _next;

  Face of(Card card) => _all[card] ??= Face._(card, _look!, _pictures[card.look?.picture]);

  void show(List<Card> cards, Look look, Map<String, ui.Image> pictures) {
    final isOther = look != _look, here = cards.toSet();
    _all.removeWhere((card, face) {
      final picture = card.look?.picture, isStale = isOther || !here.contains(card) || (picture != null && pictures[picture] != _pictures[picture]);
      if (isStale) face.dispose();
      return isStale;
    });
    _look = look;
    _pictures = pictures;
    _cards = [for (final card in cards) if (card.chart == null) card];
    _next ??= Timer(_pause, _prepare);
  }

  /// A few cards between two frames, so that nobody waits for their letters and images later.
  static const _pause = Duration(milliseconds: 5), _slice = Duration(milliseconds: 2);

  /// Of more cards, images would take too much memory.
  static const _mostImages = 300;

  void _prepare() {
    _next = null;
    final spent = Stopwatch()..start();
    for (final (i, card) in _cards.indexed) {
      if (_all[card]?._isAsked ?? false) continue;
      final face = of(card);
      i < _mostImages ? unawaited(face._makeImages(card.size)) : face._isAsked = true;
      if (spent.elapsed < _slice) continue;
      _next = Timer(_pause, _prepare);
      return;
    }
  }

  void dispose() {
    _next?.cancel();
    for (final face in _all.values) {
      face.dispose();
    }
    _all.clear();
  }
}
