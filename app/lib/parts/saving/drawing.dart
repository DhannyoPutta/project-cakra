// A card as one SVG file that needs nothing of this app: the same lines, colours and words, at the
// same places. Words of a project are only ever written as words.

import 'dart:convert';
import 'dart:math';
import 'dart:ui' as ui;

import 'package:flutter/rendering.dart';
import 'package:flutter/widgets.dart';

import '../chart/pieces.dart';
import '../chart/plot.dart' show Box;
import '../press.dart' show RingPainter;
import 'passing.dart';

/// Below the last thing, as far as the card begins above the first one.
const _edge = 16.0;

/// Copies of what a card shows, at their real size. Whoever takes them also ends them.
class CardPieces {
  CardPieces._(this.pieces, this.size, this._images);
  final List<Piece> pieces;
  final Size size;
  final List<ui.Image> _images;

  void dispose() {
    for (final image in _images) {
      image.dispose();
    }
  }
}

/// All that shows now of the card at `context`.
CardPieces piecesOf(BuildContext context) {
  final card = context.findRenderObject()! as RenderBox, reader = _Reader(), pieces = <Piece>[];
  final low = reader._inside(context as Element, card, pieces, Offset.zero);
  // The cards beside it can be higher, and the room for that is not needed here.
  return CardPieces._(pieces, Size(card.size.width, min(card.size.height, low + _edge).ceilToDouble()), reader._images);
}

class _Reader {
  final _images = <ui.Image>[];

  /// Reads what is below `element`, whose own box is `parent`, and says how far down it goes.
  double _inside(Element element, RenderObject parent, List<Piece> to, Offset at) {
    var low = 0.0;
    element.visitChildren((child) => low = max(low, _one(child, parent, to, at)));
    return low;
  }

  double _one(Element element, RenderObject parent, List<Piece> to, Offset at) {
    if (element.widget is Passing) return 0;
    if (element is! RenderObjectElement) return _inside(element, parent, to, at);
    final own = element.renderObject;
    final way = [own];
    for (var up = own; !identical(up, parent); way.add(up)) {
      final next = up.parent;
      // What lies over the whole window is no part of the card.
      if (next == null) return 0;
      if (!next.paintsChild(up)) return 0;
      up = next;
    }
    final place = own.getTransformTo(parent), scale = place.getMaxScaleOnAxis(), by = Offset(place.storage[12], place.storage[13]);
    if ((scale - 1).abs() < 0.001) return _own(element, own, to, at + by);
    final pieces = <Piece>[], low = _own(element, own, pieces, Offset.zero);
    if (pieces.isNotEmpty) to.add(GroupPiece(pieces, at: at + by, scale: scale));
    return low == 0 ? 0 : at.dy + by.dy + low * scale;
  }

  double _own(RenderObjectElement element, RenderObject own, List<Piece> to, Offset at) {
    final size = own is RenderBox && own.hasSize ? own.size : Size.zero, widget = element.widget;
    final Box box = (x: at.dx, y: at.dy, wide: size.width, high: size.height);
    double inside([List<Piece>? pieces]) => _inside(element, own, pieces ?? to, at);

    /// All below it, in a group.
    double grouped({double opacity = 1, Box? window, double round = 0}) {
      final pieces = <Piece>[], low = inside(pieces);
      if (pieces.isNotEmpty) to.add(GroupPiece(pieces, opacity: opacity, window: window, round: round));
      return window == null ? low : min(low, window.y + window.high);
    }

    switch (own) {
      case RenderParagraph():
        return max(_words(own, to, at), inside());
      case RenderImage(:final image?):
        _image(image, own.fit ?? BoxFit.scaleDown, box, to);
        return at.dy + size.height;
      case RenderCustomPaint(:final painter, :final foregroundPainter):
        final isDrawn = _painted(painter, size, to, at), below = inside(), isOver = _painted(foregroundPainter, size, to, at);
        return isDrawn || isOver ? max(below, at.dy + size.height) : below;
      case RenderDecoratedBox(:final BoxDecoration decoration, :final position):
        if (position == DecorationPosition.background) _box(decoration, box, to);
        final low = inside();
        if (position == DecorationPosition.foreground) _box(decoration, box, to);
        return low;
      case RenderTable():
        _rows(own, to, at);
        return inside();
      case RenderOpacity(:final opacity) when opacity < 1:
        return grouped(opacity: opacity);
      case RenderAnimatedOpacity(:final opacity) when opacity.value < 1:
        return grouped(opacity: opacity.value);
      case RenderClipRect(clipper: null, :final clipBehavior) when clipBehavior != Clip.none:
        return grouped(window: box);
      case RenderClipRRect(clipper: null, :final clipBehavior, :final borderRadius) when clipBehavior != Clip.none:
        return grouped(window: box, round: borderRadius.resolve(TextDirection.ltr).topLeft.x);
      // What one would have to scroll to is not in the drawing.
      case RenderAbstractViewport():
        return grouped(window: box);
    }
    if (widget is ColoredBox && widget.color.a > 0) to.add(BoxPiece(box, fill: widget.color));
    return inside();
  }

  void _box(BoxDecoration decoration, Box box, List<Piece> to) {
    final BoxDecoration(:color, :gradient, :border, :borderRadius) = decoration;
    if (box.wide <= 0 || box.high <= 0) return;
    final round = min(decoration.shape == BoxShape.circle ? double.infinity : (borderRadius?.resolve(TextDirection.ltr).topLeft.x ?? 0), min(box.wide, box.high) / 2);
    if ((color?.a ?? 0) > 0 || gradient is LinearGradient) to.add(BoxPiece(box, round: round, fill: gradient == null ? color : null, ramp: gradient is LinearGradient ? gradient : null));
    if (border case Border(:final top, :final bottom, :final left)) {
      final BorderSide(:color, :width, :style) = bottom;
      if (border.isUniform && style != BorderStyle.none && width > 0) {
        to.add(BoxPiece((x: box.x + width / 2, y: box.y + width / 2, wide: box.wide - width, high: box.high - width), round: max(0, round - width / 2), stroke: color, thick: width));
        return;
      }
      if (style != BorderStyle.none && width > 0) to.add(BoxPiece((x: box.x, y: box.y + box.high - width, wide: box.wide, high: width), fill: color));
      if (top.style != BorderStyle.none && top.width > 0) to.add(BoxPiece((x: box.x, y: box.y, wide: box.wide, high: top.width), fill: top.color));
      if (left.style != BorderStyle.none && left.width > 0) to.add(BoxPiece((x: box.x, y: box.y, wide: left.width, high: box.high), fill: left.color));
    }
  }

  void _rows(RenderTable table, List<Piece> to, Offset at) {
    for (final (i, decoration) in table.rowDecorations.indexed) {
      if (decoration is! BoxDecoration || i >= table.rows) continue;
      final row = table.getRowBox(i);
      _box(decoration, (x: at.dx + row.left, y: at.dy + row.top, wide: row.width, high: row.height), to);
    }
  }

  void _image(ui.Image image, BoxFit fit, Box box, List<Piece> to) {
    final own = image.clone(), size = Size(image.width.toDouble(), image.height.toDouble());
    _images.add(own);
    final fitted = applyBoxFit(fit, size, Size(box.wide, box.high)).destination, place = Alignment.center.inscribe(fitted, rectOf(box));
    to.add(ImagePiece((x: place.left, y: place.top, wide: place.width, high: place.height), own));
  }

  /// Whether anything was drawn.
  bool _painted(CustomPainter? painter, Size size, List<Piece> to, Offset at) {
    // A ring is only there for whoever uses the keyboard.
    if (painter == null || painter is RingPainter || size.isEmpty) return false;
    if (painter is PiecedIn) {
      final pieces = _copied(painter.piecesIn(size));
      if (pieces.isEmpty) return false;
      to.add(GroupPiece(pieces, at: at));
      return true;
    }
    // Nobody knows what such a painter does, so it comes along as an image.
    final recorder = ui.PictureRecorder(), canvas = Canvas(recorder)..scale(_sharp);
    painter.paint(canvas, size);
    final picture = recorder.endRecording(), image = picture.toImageSync((size.width * _sharp).ceil(), (size.height * _sharp).ceil());
    picture.dispose();
    _images.add(image);
    to.add(ImagePiece((x: at.dx, y: at.dy, wide: image.width / _sharp, high: image.height / _sharp), image));
    return true;
  }

  /// A chart can end its image of points before the file is written.
  List<Piece> _copied(List<Piece> pieces) => [
    for (final piece in pieces)
      switch (piece) {
        ImagePiece(:final box, :final image) => () {
          final own = image.clone();
          _images.add(own);
          return ImagePiece(box, own);
        }(),
        GroupPiece(:final pieces, :final at, :final scale, :final opacity, :final window, :final round) => GroupPiece(
          _copied(pieces), at: at, scale: scale, opacity: opacity, window: window, round: round,
        ),
        _ => piece,
      },
  ];

  /// Each line of a text where the app has it.
  double _words(RenderParagraph text, List<Piece> to, Offset at) {
    var low = 0.0, from = 0;
    final lines = <_Line>[];
    void read(InlineSpan span, TextStyle style) {
      final own = style.merge(span.style);
      if (span is! TextSpan) {
        from += 1;
        return;
      }
      final letters = _Letters.of(own, text.textScaler);
      _Line? line;
      for (final letter in (span.text ?? '').characters) {
        final boxes = text.getBoxesForSelection(TextSelection(baseOffset: from, extentOffset: from += letter.length)), box = boxes.where((box) => box.right > box.left).firstOrNull;
        if (box == null) {
          // Where a line ends, a space has no room, but two words are still two.
          if (line != null && letter.trim().isEmpty && !line.words.endsWith(' ')) line.words += ' ';
          continue;
        }
        if (line != null && (line.top - box.top).abs() <= 2) {
          line.words += letter;
        } else {
          final middle = (box.top + box.bottom) / 2;
          lines.add(line = _Line(letter, box.left, box.top, middle - letters.high / 2 + letters.up, own));
          low = max(low, at.dy + middle + letters.high / 2);
        }
      }
      for (final child in span.children ?? const <InlineSpan>[]) {
        read(child, own);
      }
    }

    read(text.text, const TextStyle());
    // Words that have no room end in `…`, which is not in the text.
    if (text.didExceedMaxLines && text.overflow == TextOverflow.ellipsis && lines.isNotEmpty) lines.last.words = '${lines.last.words.trimRight()}…';
    for (final one in lines) {
      to.add(WordsPiece(at.dx + one.left, at.dy + one.y, one.words, one.style));
    }
    return low;
  }
}

class _Line {
  _Line(this.words, this.left, this.top, this.y, this.style);
  String words;
  final double left, top, y;
  final TextStyle style;
}

/// How high letters are, and how much of that is above the line they stand on.
class _Letters {
  const _Letters(this.high, this.up);
  final double high, up;

  static _Letters of(TextStyle style, TextScaler scaler) {
    final plain = TextStyle(fontFamily: style.fontFamily, fontFamilyFallback: style.fontFamilyFallback, fontSize: style.fontSize, fontWeight: style.fontWeight);
    final painter = TextPainter(text: TextSpan(text: 'x', style: plain), textScaler: scaler, textDirection: TextDirection.ltr)..layout();
    final own = _Letters(painter.height, painter.computeDistanceToActualBaseline(TextBaseline.alphabetic));
    painter.dispose();
    return own;
  }
}

/// So many pixels has an image of what has no pieces, for one of the app.
const _sharp = 3.0;

/// Writes them on this colour.
Future<String> drawingOf(CardPieces card, Color paper) async {
  final images = <ui.Image, String>{};
  Future<void> read(List<Piece> pieces) async {
    for (final piece in pieces) {
      if (piece is GroupPiece) await read(piece.pieces);
      if (piece is ImagePiece) {
        final bytes = await piece.image.toByteData(format: ui.ImageByteFormat.png);
        images[piece.image] = base64Encode(bytes!.buffer.asUint8List());
      }
    }
  }

  await read(card.pieces);
  final Size(:width, :height) = card.size;
  final writer = _Writer(images);
  writer.add('<svg xmlns="http://www.w3.org/2000/svg" width="${_short(width)}" height="${_short(height)}" viewBox="0 0 ${_short(width)} ${_short(height)}">');
  writer._piece(BoxPiece((x: 0, y: 0, wide: width, high: height), fill: paper));
  card.pieces.forEach(writer._piece);
  writer.add('</svg>');
  return writer.text.toString();
}

/// Two digits are enough for a pixel.
String _short(double number) {
  final short = (number * 100).round() / 100;
  return short == short.roundToDouble() ? '${short.round()}' : '$short';
}

String _hex(Color colour) => '#${(colour.toARGB32() & 0xffffff).toRadixString(16).padLeft(6, '0')}';

/// Without signs that no such file may have.
String _clean(String words) => String.fromCharCodes(words.runes.where((one) => one == 9 || one == 10 || one == 13 || (one >= 0x20 && one != 0x200b && !(one >= 0xd800 && one < 0xe000) && one != 0xfffe && one != 0xffff)));

/// As words of a file, and never as a part of its markup.
String _safe(String words) => _clean(words).replaceAll('&', '&amp;').replaceAll('<', '&lt;').replaceAll('>', '&gt;').replaceAll('"', '&quot;');

class _Writer {
  _Writer(this.images);
  final Map<ui.Image, String> images;
  final text = StringBuffer();
  int _made = 0;

  void add(String words) => text.write(words);

  /// What is null is left out. Nothing that a project can write goes in here without `_safe`.
  void _tag(String name, Map<String, Object?> about, [String? inside]) {
    add('<$name');
    for (final MapEntry(:key, :value) in about.entries) {
      if (value != null) add(' $key="${value is double ? _short(value) : _safe('$value')}"');
    }
    add(inside == null ? '/>' : '>$inside</$name>');
  }

  /// A colour, and how much of it shows.
  Map<String, Object?> _in(String what, Color? colour) =>
      colour == null || colour.a == 0 ? {what: what == 'fill' ? 'none' : null} : {what: _hex(colour), if (colour.a < 1) '$what-opacity': colour.a};

  void _piece(Piece piece) {
    switch (piece) {
      case PathPiece(:final path, :final fill, :final stroke, :final thick, :final dashes, :final isRound, :final hasRoundEnds):
        _tag('path', {
          'd': path, ..._in('fill', fill), ..._in('stroke', stroke),
          if (stroke != null) ...{'stroke-width': thick, 'stroke-dasharray': dashes?.map(_short).join(' '), 'stroke-linejoin': isRound ? 'round' : null, 'stroke-linecap': hasRoundEnds ? 'round' : null},
        });
      case BoxPiece(:final box, :final round, :final fill, :final ramp, :final stroke, :final thick):
        String? id;
        if (ramp != null) {
          final colours = ramp.colors, stops = ramp.stops;
          id = 'ramp-${_made += 1}';
          add('<linearGradient id="$id">');
          for (final (i, colour) in colours.indexed) {
            _tag('stop', {'offset': stops?[i] ?? i / max(1, colours.length - 1), ..._in('stop', colour).map((key, value) => MapEntry(key == 'stop' ? 'stop-color' : key, value))});
          }
          add('</linearGradient>');
        }
        _tag('rect', {
          ..._placed(box), 'rx': round > 0 ? round : null, if (id != null) 'fill': 'url(#$id)' else ..._in('fill', fill), ..._in('stroke', stroke),
          'stroke-width': stroke == null ? null : thick,
        });
      case WordsPiece(:final x, :final y, :final words, :final style, :final anchor, :final rim, :final rimWide):
        final TextStyle(:decoration, :fontWeight, :fontFeatures, :fontStyle) = style;
        _tag('text', {
          'x': x, 'y': y, ..._in('fill', style.color ?? const Color(0xff000000)),
          if (rim != null) ...{..._in('stroke', rim), 'stroke-width': rimWide, 'stroke-linejoin': 'round', 'paint-order': 'stroke'},
          'text-anchor': anchor == 'start' ? null : anchor, 'font-family': [?style.fontFamily, ...?style.fontFamilyFallback, 'sans-serif'].map((name) => name.contains(' ') ? "'$name'" : name).join(', '),
          'font-size': style.fontSize ?? 14.0, 'font-weight': '${fontWeight?.value ?? 400}', 'font-style': fontStyle == FontStyle.italic ? 'italic' : null,
          'font-variant-numeric': (fontFeatures ?? const []).any((one) => one.feature == 'tnum') ? 'tabular-nums' : null,
          'text-decoration': decoration?.contains(TextDecoration.lineThrough) ?? false ? 'line-through' : decoration?.contains(TextDecoration.underline) ?? false ? 'underline' : null,
          'xml:space': 'preserve',
        }, _safe(words));
      case ImagePiece(:final box, :final image):
        _tag('image', {..._placed(box), 'preserveAspectRatio': 'none', 'href': 'data:image/png;base64,${images[image]}'});
      case GroupPiece(:final pieces, :final at, :final scale, :final opacity, :final window, :final round):
        final id = window == null ? null : 'window-${_made += 1}';
        if (window != null) {
          add('<clipPath id="$id">');
          _tag('rect', {..._placed(window), 'rx': round > 0 ? round : null});
          add('</clipPath>');
        }
        final way = [if (at != Offset.zero) 'translate(${_short(at.dx)} ${_short(at.dy)})', if (scale != 1) 'scale($scale)'].join(' ');
        add('<g${way == '' ? '' : ' transform="$way"'}${opacity < 1 ? ' opacity="${_short(opacity)}"' : ''}>${id == null ? '' : '<g clip-path="url(#$id)">'}');
        pieces.forEach(_piece);
        add(id == null ? '</g>' : '</g></g>');
    }
  }

  Map<String, Object?> _placed(Box box) => {'x': box.x, 'y': box.y, 'width': max(0.0, box.wide), 'height': max(0.0, box.high)};
}
