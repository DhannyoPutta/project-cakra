// Reads an SVG and draws it, as Matplotlib, Graphviz, Illustrator or Inkscape write it.
//
// The file may be from anybody: nothing outside of it is ever loaded, it runs no scripts and has no
// links. What is not known here is left out and named in `missing`.

import 'dart:convert';
import 'dart:isolate';
import 'dart:math';
import 'dart:typed_data';
import 'dart:ui' as ui;

import 'package:flutter/painting.dart';

import '../look/path.dart';
import '../look/theme.dart';
import '../parts/photo.dart' show mostPoints;
import 'filters.dart';
import 'style.dart';
import 'xml.dart';

class Drawing {
  Drawing._(this.size, this.missing, this._box, this._fit, this._picture);

  /// As the file says it, in pixels.
  final Size size;

  /// What it has and does not show here, such as `filters`.
  final List<String> missing;
  final Rect _box;
  final String? _fit;
  final ui.Picture _picture;

  void paint(Canvas canvas, Size size) {
    final (turn, _) = _into(_box, size, _fit);
    canvas
      ..save()
      ..clipRect(Offset.zero & size)
      ..transform(turn.matrix)
      ..drawPicture(_picture)
      ..restore();
  }

  /// The same picture, read again. Only what was read has smaller versions of itself on the graphics
  /// card. Without them a small card shows only some of the points, and edges are jagged.
  static Future<ui.Image> _layered(ui.Image drawn) async {
    try {
      final points = await ui.ImmutableBuffer.fromUint8List((await drawn.toByteData())!.buffer.asUint8List());
      final raw = ui.ImageDescriptor.raw(points, width: drawn.width, height: drawn.height, pixelFormat: ui.PixelFormat.rgba8888);
      try {
        final codec = await raw.instantiateCodec();
        try {
          return (await codec.getNextFrame()).image;
        } finally {
          codec.dispose();
        }
      } finally {
        raw.dispose();
        points.dispose();
      }
    } finally {
      drawn.dispose();
    }
  }

  /// With `maxSide` as its longer side. Who asks for it has to dispose it.
  Future<ui.Image> toImage(int maxSide) async {
    final scale = maxSide / size.longestSide, width = max(1, (size.width * scale).round()), height = max(1, (size.height * scale).round());
    final recorder = ui.PictureRecorder();
    paint(Canvas(recorder), Size(width.toDouble(), height.toDouble()));
    final picture = recorder.endRecording();
    try {
      return await _layered(await picture.toImage(width, height));
    } finally {
      picture.dispose();
    }
  }

  void dispose() => _picture.dispose();
}

/// Either the drawing or why there is none, as the end of "It cannot be shown: …".
Future<({Drawing? drawing, String? wrong})> readSvg(Uint8List bytes) async {
  final images = <String, ui.Image>{};
  try {
    // A large text would hold up the window.
    final root = bytes.length > 512 * 1024 && bytes.length <= mostBytes ? await Isolate.run(() => readXml(textOf(bytes))) : readXml(textOf(bytes));
    final reader = _Reader(root, images);
    await reader.decode();
    return (drawing: await reader.read(), wrong: null);
  } on Unreadable catch (wrong) {
    return (drawing: null, wrong: wrong.why);
  } on Object {
    // Whatever else goes wrong in a file from anybody, there is a reason to read, and not an empty place.
    return (drawing: null, wrong: 'something in it cannot be read');
  } finally {
    // The drawing keeps what it needs of them.
    for (final image in images.values) {
      image.dispose();
    }
  }
}

/// Where a box goes in a place of this size, by `preserveAspectRatio`, and whether it can be larger than the place.
(Turn, bool) _into(Rect box, Size place, String? how) {
  final across = place.width / box.width, down = place.height / box.height;
  final words = (how ?? '').split(' ').where((word) => word.isNotEmpty && word != 'defer').toList(), align = words.firstOrNull ?? 'xMidYMid';
  if (align == 'none') return (Turn(across, 0, 0, down, -box.left * across, -box.top * down), false);
  final isSlice = words.contains('slice'), scale = isSlice ? max(across, down) : min(across, down);
  final left = place.width - box.width * scale, top = place.height - box.height * scale;
  final x = align.contains('xMin') ? 0.0 : align.contains('xMax') ? left : left / 2;
  final y = align.contains('YMin') ? 0.0 : align.contains('YMax') ? top : top / 2;
  return (Turn(scale, 0, 0, scale, x - box.left * scale, y - box.top * scale), isSlice);
}

const _inItself = Unreadable('a part of it is in itself'), _tooMuch = Unreadable('too much of it lies on each other');

/// How often the whole view may be covered by what lets others through.
const _mostCover = 400;
const _mostWork = 150000, _mostLayers = 400, _mostSmallLayers = 20000, _mostDashes = 50000, _mostTiles = 20000, _mostImages = 200;

/// Each layer in another one keeps a whole picture in the memory.
const _mostNested = 16;

/// So long can one part hold up the window. Everything is counted, so this is only for what nobody thought of.
const _tooLong = Duration(seconds: 2);

/// What a part has that does not go on to the parts in it.
const _own = {
  'opacity', 'clip-path', 'mask', 'filter', 'display', 'stop-color', 'stop-opacity', 'overflow', 'transform', 'vector-effect',
  'mix-blend-mode', 'mask-type', 'flood-color', 'flood-opacity', 'color-interpolation-filters',
};

/// These are for other parts, or for nobody who looks.
const _silent = {
  'defs', 'symbol', 'clipPath', 'linearGradient', 'radialGradient', 'pattern', 'marker', 'mask', 'filter', 'style', 'title', 'desc', 'metadata',
  'view', 'cursor',
};
const _shapes = {'path', 'rect', 'circle', 'ellipse', 'line', 'polyline', 'polygon'};

typedef _Look = ({Wearing wear, Map<String, String> own});
typedef _Fade = ({String kind, Map<String, String> values, List<Color> colours, List<double> stops});

class _Reader {
  _Reader(this.root, this.images) {
    // Not by itself again for each part, because a file can be deep.
    final waiting = [root];
    while (waiting.isNotEmpty) {
      final part = waiting.removeLast();
      if (part.values['id'] case final id?) _ids.putIfAbsent(id, () => part);
      if (part.name == 'style') _rules.read(part.words);
      if (part.name == 'image') _pictures.add(part);
      waiting.addAll(part.parts.toList().reversed);
    }
    if (_rules.hasOthers) _missing.add('some rules of its styles');
  }

  final Part root;
  final Map<String, ui.Image> images;
  final _ids = <String, Part>{}, _pictures = <Part>[], _rules = Rules(), _missing = <String>{};
  final _open = <Part>{}, _clips = <String, List<Path>?>{}, _fades = <String, _Fade?>{};
  final _pieces = <ui.Picture>[];
  late Canvas _canvas;
  bool _isDrawing = false;
  late Size _view;
  int _work = 0, _layers = 0, _smallLayers = 0, _dashes = 0, _tiles = 0, _painted = 0, _uses = 0;

  /// How many layers are open now, and how many there were at most.
  int _nested = 0, _deepest = 0;

  void _step([int count = 1]) {
    if ((_work += count) > _mostWork) throw const Unreadable('it has too many parts');
    if (_watch.elapsed > _tooLong) throw const Unreadable('it takes too long');
  }

  /// The size of what is painted on now, and how much of it was, in its own units.
  Size _place = Size.zero;
  double _covered = 0, _allowed = 0;

  /// The same without how much work each is. A layer is put onto what is below as far as something is in it.
  double _seen = 0;

  /// Where something was painted since the last [_keep], as it is on the screen.
  Rect? _inked;

  void _ink(Rect bounds, [double around = 0]) {
    final place = _turnOf(_canvas).around(bounds.inflate(around)), known = _inked;
    final all = known == null ? place : known.expandToInclude(place);
    // What is not a number is anywhere.
    _inked = all.left.isNaN || all.top.isNaN || all.right.isNaN || all.bottom.isNaN ? Rect.largest : all;
  }

  static Turn _turnOf(Canvas canvas) {
    final now = canvas.getTransform();
    return Turn(now[0], now[1], now[4], now[5], now[12], now[13]);
  }

  static double _sizeOf(Canvas canvas) => _turnOf(canvas).size;

  /// Counts what is painted, because a small file can cover the view many thousand times.
  /// `line` is the thickness of a line along `path`, which covers less than its bounds. A layer covers the upright place
  /// around its bounds, also when they are thin and turned.
  void _cover(Rect bounds, double weight, {double? line, Path? path, Around? beyond, bool isLayer = false}) {
    final now = _canvas.getTransform(), across = sqrt(now[0] * now[0] + now[1] * now[1]), down = sqrt(now[4] * now[4] + now[5] * now[5]);
    final around = bounds.inflate(line ?? 0);
    // What a blur needs around its place is painted too, also outside of the view.
    final more = Size(2 * (beyond?.across ?? 0) * across, 2 * (beyond?.down ?? 0) * down);
    final size = isLayer && !_isUpright ? _turnOf(_canvas).around(around).size : Size(around.width * across, around.height * down);
    var area = (min(_place.width, size.width) + more.width) * (min(_place.height, size.height) + more.height);
    if (area.isNaN) area = _place.width * _place.height;
    var edges = 0.0;
    if (path != null) {
      final long = min(_longOf(path) * max(across, down), _cornersOf(path) * 3 * _place.longestSide);
      if (line != null) area = min(area, long * line * max(across, down));
      // Each edge is work of its own, as much as so many points.
      final isUpright = _cornersOf(path) <= _box && _isUpright;
      edges = long * _point * (isUpright ? 2 : _cornersOf(path) <= _few ? 50 : line != null ? (_cornersOf(path) <= 1000 ? 80 : 45) : (_isDense(path) ? 30 : 120) + _beside(path, long) / 50);
    }
    _seen += area;
    _spend(area * weight + edges);
  }

  /// What nobody can count is as much as the whole.
  void _spend(double area) {
    _covered += area.isFinite ? area : _allowed / _mostCover;
    if (_covered > _allowed) throw _tooMuch;
  }

  /// How many edges are beside each other, on average, if `long` is how long all of them are.
  double _beside(Path path, double long) => long / max(1e-9, max(_point, path.getBounds().shortestSide * _stretch));

  bool get _isUpright {
    final now = _turnOf(_canvas);
    return now.b == 0 && now.c == 0;
  }

  /// A clip that is not upright is work by itself, however small it is, and also for what is painted in it.
  void _clip(Path path) {
    if (_cornersOf(path) > _box || !_isUpright) {
      _cover(path.getBounds(), 0.1, path: path);
      _spend(12000 * _point * _point);
    }
    _canvas.clipPath(path, doAntiAlias: !_isDense(path));
  }

  void _clipTo(Rect rect) => _isUpright ? _canvas.clipRect(rect) : _clip(_count(Path()..addRect(rect), _box));

  /// Whether so many edges of it are side by side that nobody sees whether each is smooth. With smooth ones it can take a
  /// hundred times longer to fill.
  bool _isDense(Path path) => _cornersOf(path) > 1000 && _longOf(path) * _stretch > 1000 * _place.longestSide;

  /// How much larger the canvas makes things now, in the direction in which it is most.
  double get _stretch {
    final Turn(:a, :b, :c, :d) = _turnOf(_canvas);
    return sqrt(max(a * a + b * b, c * c + d * d));
  }

  /// How large a point of the screen is, if the whole is 1,200 wide.
  double _point = 1;

  /// How long a path is, and how many corners it has at most.
  final _long = Expando<double>(), _corners = Expando<int>();
  double _longOf(Path path) => _long[path] ??= path.computeMetrics().fold<double>(0, (sum, one) => sum + one.length);

  static const _box = 4, _few = 8;
  int _cornersOf(Path path) => _corners[path] ?? _few;

  /// `ink` is what the paint is from. For each point, a gradient looks through its colours.
  double _weightOf(Paint paint, Ink ink) => paint.shader != null ? 4 + (_fades[ink.id]?.stops.length ?? 0) / 40 : paint.color.a < 1 ? 1 : 0.1;

  /// How long the paths were that were read, and those of each clip.
  int _letters = 0;
  final _read = <Part>{}, _lettersOf = <String, int>{}, _paths = <Part, Path>{};

  /// A long one counts more when it is shown again.
  void _stepAlong(Part part, String text) {
    _letters += text.length;
    _step(text.length ~/ (_read.add(part) ? 200 : 20));
  }

  // ---- The pictures in it.

  static final _data = RegExp(r'^\s*data:image/(png|jpe?g)\s*(?:;[^,;]*)*;\s*base64\s*,', caseSensitive: false);

  Future<void> decode() async {
    var points = 0;
    for (final part in _pictures) {
      final address = part.values['href'];
      if (address == null || images.containsKey(address)) continue;
      final start = _data.matchAsPrefix(address.length > 200 ? address.substring(0, 200) : address);
      if (start == null) {
        _missing.add(address.trimLeft().startsWith('data:') ? 'a picture of a kind that is not known' : 'pictures from outside');
        continue;
      }
      if (images.length >= _mostImages) {
        _missing.add('some of its many pictures');
        break;
      }
      ui.ImageDescriptor? descriptor;
      ui.Codec? codec;
      try {
        final buffer = await ui.ImmutableBuffer.fromUint8List(base64.decode(base64.normalize(address.substring(start.end).replaceAll(RegExp(r'\s'), ''))));
        descriptor = await ui.ImageDescriptor.encoded(buffer);
        // All of them are there at the same time.
        final all = points + descriptor.width * descriptor.height;
        if (all > mostPoints) {
          _missing.add('a picture that is too large');
          continue;
        }
        points = all;
        codec = await descriptor.instantiateCodec();
        images[address] = (await codec.getNextFrame()).image;
      } on Object {
        _missing.add('a picture that is broken');
      } finally {
        codec?.dispose();
        descriptor?.dispose();
      }
    }
  }

  // ---- The whole.

  final _boxes = <Part, Rect?>{};
  Rect? _boxOf(Part part) => _boxes.putIfAbsent(part, () {
    final box = part.values['viewBox'];
    if (box == null) return null;
    final numbers = numbersIn(box);
    return numbers.length < 4 || numbers[2] <= 0 || numbers[3] <= 0 ? null : Rect.fromLTWH(numbers[0], numbers[1], numbers[2], numbers[3]);
  });

  Future<Drawing> read() async {
    double? side(String name) {
      final text = root.values[name], length = text == null || text.trim().endsWith('%') ? null : lengthOf(text);
      if (length != null && length <= 0) throw const Unreadable('it has no size');
      return length;
    }

    final box = _boxOf(root), wide = side('width'), high = side('height');
    final size = box == null ? Size(wide ?? 300, high ?? 150) : Size(
      wide ?? (high == null ? box.width : high * box.width / box.height),
      high ?? (wide == null ? box.height : wide * box.height / box.width),
    );
    final whole = box ?? Offset.zero & size;
    if (!size.isFinite || size.aspectRatio < 1e-4 || size.aspectRatio > 1e4 || whole.width < 1e-6 || whole.height < 1e-6) {
      throw const Unreadable('it has no size that can be shown');
    }
    _view = _place = whole.size;
    _point = whole.longestSide / 1200;
    _allowed = _mostCover * whole.width * whole.height;
    try {
      final picture = await _recordAll();
      if (_painted == 0) {
        picture.dispose();
        throw Unreadable(_missing.isEmpty ? 'there is nothing in it' : 'there is nothing in it but ${_missing.join(', ')}');
      }
      return Drawing._(size, _missing.toList()..sort(), whole, root.values['preserveAspectRatio'], picture);
    } finally {
      for (final piece in _pieces) {
        piece.dispose();
      }
    }
  }

  /// So long nothing else in the window has to wait.
  static const _slice = Duration(milliseconds: 6);
  final _watch = Stopwatch();

  Future<ui.Picture> _recordAll() async {
    final recorder = ui.PictureRecorder();
    _canvas = Canvas(recorder);
    _isDrawing = true;
    _watch.start();
    try {
      if (_enter(root, Wearing()) case (:final look, :final leave)?) {
        await _drawAll(root.parts, look.wear);
        leave();
      }
    } catch (_) {
      recorder.endRecording().dispose();
      rethrow;
    }
    return recorder.endRecording();
  }

  /// Draws parts one after the other, also those in groups, and lets the window go on in between.
  Future<void> _drawAll(Iterable<Part> parts, Wearing around) async {
    for (final part in parts) {
      if (_watch.elapsed > _slice) {
        await Future<void>.delayed(Duration.zero);
        _watch.reset();
      }
      if (part.name != 'g' || part.parts.isEmpty) {
        _draw(part, around);
        continue;
      }
      if (!_open.add(part)) throw _inItself;
      if (_enter(part, around) case (:final look, :final leave)?) {
        await _drawAll(part.parts, look.wear);
        leave();
      }
      _open.remove(part);
    }
  }

  ui.Picture _record(void Function() draw) {
    final before = _isDrawing ? _canvas : null, recorder = ui.PictureRecorder();
    _canvas = Canvas(recorder);
    _isDrawing = true;
    try {
      draw();
    } catch (_) {
      recorder.endRecording().dispose();
      rethrow;
    } finally {
      if (before != null) _canvas = before;
    }
    return recorder.endRecording();
  }

  // ---- How a part looks.

  _Look _lookOf(Part part, Wearing around) {
    final (:own, :worn, :work) = _saidOf(part);
    final space = part.values['space'];
    if (worn.isEmpty && space == null) return (wear: around, own: own);
    _step(work);
    final wear = Wearing.of(around);
    if (space != null) wear.keepsSpaces = space == 'preserve';
    for (final (key, value) in worn) {
      wear.put(key, value);
    }
    return (wear: wear, own: own);
  }

  /// What each part says, read once, because a part can be shown many thousand times. `worn` goes on to the parts in it.
  final _said = <Part, ({Map<String, String> own, List<(String, String)> worn, int work})>{};
  ({Map<String, String> own, List<(String, String)> worn, int work}) _saidOf(Part part) => _said[part] ??= () {
    final all = _rules.saidOf(part, _step);
    // Other values can depend on these.
    const first = ['color', 'font', 'font-size'];
    final own = {for (final MapEntry(:key, :value) in all.entries) if (_own.contains(key)) key: value};
    final worn = [
      for (final name in first) if (all[name] case final value?) (name, value),
      for (final MapEntry(:key, :value) in all.entries) if (!_own.contains(key) && !first.contains(key)) (key, value),
    ];
    return (own: own, worn: worn, work: worn.fold(0, (sum, one) => sum + one.$2.length) ~/ 100);
  }();

  /// A long one can be read for each of many parts.
  final _turns = <String, Turn>{};
  Turn _turnIn(String? text) => text == null ? Turn.none : _turns[text] ??= Turn.read(text);

  /// Does `draw` with the place, the clip and the opacity of a part. `boundsOf` is there when it has a
  /// size of its own, and `isOne` when it paints only once, so that it needs no layer for its opacity.
  void _around(Part part, Wearing around, void Function(_Look look) draw, {Rect Function(_Look look)? boundsOf, bool Function(_Look look)? isOne}) {
    if (_enter(part, around, boundsOf: boundsOf, isOne: isOne) case (:final look, :final leave)?) {
      draw(look);
      leave();
    }
  }

  /// The beginning of that, with what ends it. `null` if nothing of the part shows.
  ({_Look look, void Function() leave})? _enter(Part part, Wearing around, {Rect Function(_Look look)? boundsOf, bool Function(_Look look)? isOne}) {
    _step();
    final look = _lookOf(part, around), own = look.own;
    if (own['display'] == 'none') return null;
    final alpha = own['opacity'] == null ? 1.0 : (lengthOf(own['opacity'], whole: 1) ?? 1).clamp(0.0, 1.0);
    if (alpha == 0) return null;
    final turn = own['transform'] == null ? null : _turnIn(own['transform']);
    if (turn != null && turn.isFlat) return null;
    final clip = own['clip-path'];
    bool has(String name) => own[name] != null && own[name] != 'none';
    final maskId = has('mask') ? idIn(own['mask']) : null, maskPart = _ids[maskId], mask = maskPart?.name == 'mask' ? maskPart : null;
    if (has('mask') && maskId == null) _missing.add('masks of another kind');
    final filterId = has('filter') ? idIn(own['filter']) : null, filterPart = _ids[filterId], filter = filterPart?.name == 'filter' ? filterPart : null;
    if (has('filter') && filterId == null) _missing.add('filters');
    if (has('mix-blend-mode') && own['mix-blend-mode'] != 'normal') _missing.add('mixed colours');
    final needsSave = turn != null || clip != null, wantsLayer = mask != null || alpha < 1 && !(isOne?.call(look) ?? false);
    if (needsSave) _canvas.save();
    if (turn != null) _canvas.transform(turn.matrix);
    if (clip != null && clip != 'none') {
      final id = idIn(clip), paths = id == null ? null : _clipOf(id, boundsOf == null ? null : () => boundsOf(look));
      for (final path in paths ?? const <Path>[]) {
        _clip(path);
      }
      if (id == null) _missing.add('a clip of a kind that is not known');
    }
    final isLayer = wantsLayer && _layers < _mostLayers && _smallLayers < _mostSmallLayers && _nested < _mostNested;
    if (wantsLayer && !isLayer) _missing.add(mask == null ? 'some parts that let others through' : 'some of its many masks');
    final size = !isLayer || boundsOf == null || _hasMarks(look.wear) ? null : boundsOf(look).inflate(_thicknessOf(look.wear) * max(1, look.wear.miter));
    if (isLayer) {
      // A mask is painted everywhere, also where there is nothing.
      size == null ? _layers += mask == null ? 1 : 8 : _smallLayers++;
      _cover(size ?? _all, 0.1, isLayer: true);
      _deepest = max(_deepest, ++_nested);
      _canvas.saveLayer(size != null && size.isFinite ? size : null, Paint()..color = Color.fromRGBO(0, 0, 0, alpha));
    }
    final seen = _seen;
    _alpha = wantsLayer ? 1 : alpha;
    final after = filter == null ? null : _filter(filter, boundsOf == null ? null : () => boundsOf(look));
    return (look: look, leave: () {
      after?.call();
      if (isLayer && mask != null) _hide(mask, boundsOf?.call(look), size);
      if (isLayer) {
        _canvas.restore();
        _nested--;
        _spend(1.5 * min(_seen - seen, _place.width * _place.height));
      }
      if (needsSave) _canvas.restore();
    });
  }

  /// Larger than any view.
  static final _all = Rect.fromCenter(center: Offset.zero, width: 1e9, height: 1e9);

  /// The opacity of the one thing that is painted now.
  double _alpha = 1;

  // ---- One part.

  void _draw(Part part, Wearing around) {
    final name = part.name;
    if (_shapes.contains(name)) return _drawShape(part, around);
    if (_silent.contains(name)) return _step();
    if (!_open.add(part)) throw _inItself;
    switch (name) {
      case 'g' || 'a':
        _around(part, around, (look) {
          for (final one in part.parts) {
            _draw(one, look.wear);
          }
        });
      case 'svg':
        _around(part, around, (look) => _drawInner(part, look, null));
      case 'use':
        _around(part, around, (look) => _drawUse(part, look.wear));
      case 'switch':
        _around(part, around, (look) {
          _step(part.parts.length ~/ 50);
          final one = part.parts.where((one) => !_silent.contains(one.name) && one.name != 'foreignObject' && one.values['requiredExtensions'] == null)
              .firstOrNull;
          if (one != null) _draw(one, look.wear);
        });
      case 'text':
        _drawText(part, around);
      case 'image':
        _drawImage(part, around);
      case 'script':
        _missing.add('scripts');
      case 'foreignObject':
        _missing.add('parts of a web page');
      case 'animate' || 'animateTransform' || 'animateMotion' || 'animateColor' || 'set':
        _missing.add('movement');
      default:
        _step();
        _missing.add('"${name.length > 40 ? name.substring(0, 40) : name}"');
    }
    _open.remove(part);
  }

  double? _across(Part part, String name, Wearing wear) => lengthOf(part.values[name], whole: _view.width, letter: wear.letter);
  double? _down(Part part, String name, Wearing wear) => lengthOf(part.values[name], whole: _view.height, letter: wear.letter);
  double get _slope => sqrt((_view.width * _view.width + _view.height * _view.height) / 2);

  /// An `svg` in another one, or a `symbol` that a `use` shows, which can give it another size.
  void _drawInner(Part part, _Look look, Part? by) {
    final wear = look.wear, box = _boxOf(part);
    final place = Size(
      (by == null ? null : _across(by, 'width', wear)) ?? _across(part, 'width', wear) ?? _view.width,
      (by == null ? null : _down(by, 'height', wear)) ?? _down(part, 'height', wear) ?? _view.height,
    );
    if (place.width <= 0 || place.height <= 0) return;
    final before = _view;
    _canvas
      ..save()
      ..translate(_across(part, 'x', wear) ?? 0, _down(part, 'y', wear) ?? 0);
    if (look.own['overflow'] != 'visible' && look.own['overflow'] != 'auto') _clipTo(Offset.zero & place);
    if (box != null) _canvas.transform(_into(box, place, part.values['preserveAspectRatio']).$1.matrix);
    _view = box?.size ?? place;
    for (final one in part.parts) {
      _draw(one, wear);
    }
    _view = before;
    _canvas.restore();
  }

  /// What a `use` shows. `null` when it is not in this file.
  Part? _shownBy(Part use) {
    final address = use.values['href']?.trim() ?? '';
    if (!address.startsWith('#')) {
      if (address.isNotEmpty) _missing.add('parts of other files');
      return null;
    }
    return _ids[address.substring(1)];
  }

  void _drawUse(Part use, Wearing wear) {
    final shown = _shownBy(use);
    if (shown == null) return;
    // One in another one grows fast.
    _uses++;
    _step(_uses < 3 ? 1 : _uses * _uses * _uses);
    _canvas
      ..save()
      ..translate(_across(use, 'x', wear) ?? 0, _down(use, 'y', wear) ?? 0);
    if (shown.name == 'symbol' || shown.name == 'svg') {
      if (!_open.add(shown)) throw _inItself;
      _around(shown, wear, (look) => _drawInner(shown, look, use));
      _open.remove(shown);
    } else {
      _draw(shown, wear);
    }
    _canvas.restore();
    _uses--;
  }

  // ---- Shapes.

  Path? _pathOf(Part part, Wearing wear) {
    double x(String name) => _across(part, name, wear) ?? 0;
    double y(String name) => _down(part, name, wear) ?? 0;
    switch (part.name) {
      case 'path':
        final drawing = part.values['d'] ?? '';
        _stepAlong(part, drawing);
        return drawing.trim().isEmpty ? null : _paths[part] ??= _kept(readPath(drawing), drawing);
      case 'rect':
        final width = x('width'), height = y('height');
        if (width <= 0 || height <= 0) return null;
        final rect = Rect.fromLTWH(x('x'), y('y'), width, height);
        final ownX = _across(part, 'rx', wear), ownY = _down(part, 'ry', wear), rx = min(ownX ?? ownY ?? 0, width / 2), ry = min(ownY ?? ownX ?? 0, height / 2);
        if (rx <= 0 || ry <= 0) return _count(Path()..addRect(rect), _box);
        // Dashes start after the corner at the top left.
        final path = Path()..moveTo(rect.left + rx, rect.top), radius = Radius.elliptical(rx, ry);
        for (final (line, corner) in [
          (Offset(rect.right - rx, rect.top), Offset(rect.right, rect.top + ry)), (Offset(rect.right, rect.bottom - ry), Offset(rect.right - rx, rect.bottom)),
          (Offset(rect.left + rx, rect.bottom), Offset(rect.left, rect.bottom - ry)), (Offset(rect.left, rect.top + ry), Offset(rect.left + rx, rect.top)),
        ]) {
          path
            ..lineTo(line.dx, line.dy)
            ..arcToPoint(corner, radius: radius);
        }
        return path..close();
      case 'circle' || 'ellipse':
        final isCircle = part.name == 'circle', r = lengthOf(part.values['r'], whole: _slope, letter: wear.letter);
        final rx = isCircle ? r : _across(part, 'rx', wear) ?? _down(part, 'ry', wear), ry = isCircle ? r : _down(part, 'ry', wear) ?? rx;
        if (rx == null || ry == null || rx <= 0 || ry <= 0) return null;
        return Path()..addOval(Rect.fromCenter(center: Offset(x('cx'), y('cy')), width: 2 * rx, height: 2 * ry));
      case 'line':
        return Path()
          ..moveTo(x('x1'), y('y1'))
          ..lineTo(x('x2'), y('y2'));
      case 'polyline' || 'polygon':
        final text = part.values['points'] ?? '';
        _stepAlong(part, text);
        if (_paths[part] case final known?) return known;
        final numbers = numbersIn(text);
        if (numbers.length < 4) return null;
        return _paths[part] = _kept(Path()..addPolygon([for (var i = 0; i + 1 < numbers.length; i += 2) Offset(numbers[i], numbers[i + 1])], part.name == 'polygon'), text);
    }
    return null;
  }

  // One such as `h1` has two letters.
  Path _kept(Path path, String drawing) => _count(path, _few + drawing.length ~/ 2);

  Path _count(Path path, int corners) {
    _corners[path] = corners;
    return path;
  }

  static bool _isInk(Ink ink, double alpha) => alpha > 0 && (ink.id != null || (ink.colour?.a ?? 0) > 0);

  void _drawShape(Part part, Wearing around) {
    Path? path;
    Path pathOf(_Look look) => path ??= _pathOf(part, look.wear) ?? Path();
    _around(
      part, around, boundsOf: (look) => pathOf(look).getBounds(),
      isOne: (look) => !(_isInk(look.wear.fill, look.wear.fillAlpha) && _isInk(look.wear.stroke, look.wear.strokeAlpha)) && !_hasMarks(look.wear),
      (look) {
        final wear = look.wear;
        if (!wear.isVisible) return;
        final shape = pathOf(look), bounds = shape.getBounds();
        if (!bounds.isFinite) return;
        _fill(shape, bounds, wear);
        _stroke(shape, bounds, wear, isEven: look.own['vector-effect'] == 'non-scaling-stroke');
        if (_hasMarks(wear)) _drawMarks(part, wear);
      },
    );
  }

  void _fill(Path shape, Rect bounds, Wearing wear) {
    final alpha = wear.fillAlpha * _alpha;
    if (!_isInk(wear.fill, alpha) || bounds.isEmpty) return;
    shape.fillType = wear.isEvenOdd ? PathFillType.evenOdd : PathFillType.nonZero;
    if (_patternOf(wear.fill) case final pattern?) return _tile(pattern, shape, bounds, alpha);
    final paint = _paintOf(wear.fill, alpha, bounds);
    if (paint == null) return;
    _painted++;
    _cover(bounds, _weightOf(paint, wear.fill), path: shape);
    _ink(bounds);
    _canvas.drawPath(shape, paint..isAntiAlias = wear.isSmooth && !_isDense(shape));
  }

  void _stroke(Path shape, Rect bounds, Wearing wear, {bool isEven = false}) {
    final alpha = wear.strokeAlpha * _alpha;
    if (!_isInk(wear.stroke, alpha)) return;
    final paint = _strokeOf(wear, alpha, bounds);
    if (paint == null) return;
    if (isEven) {
      // As thick as in the drawing itself, however large its place is.
      paint.strokeWidth /= max(1e-6, _sizeOf(_canvas));
    }
    // The curves of a line that is made so much larger are cut into pieces without an end.
    if (_cornersOf(shape) > _few && bounds.longestSide * _stretch > 2000000 * _point) {
      _missing.add('a line that is far too large');
      return;
    }
    _painted++;
    _cover(bounds, max(1, _weightOf(paint, wear.stroke)), line: paint.strokeWidth, path: shape);
    _ink(bounds, paint.strokeWidth * max(1, paint.strokeMiterLimit));
    _canvas.drawPath(_dashedLike(shape, wear, paint.strokeWidth), paint..isAntiAlias = wear.isSmooth);
  }

  double _thicknessOf(Wearing wear) => lengthOf(wear.width, whole: _slope, letter: wear.letter) ?? 1;

  Paint? _strokeOf(Wearing wear, double alpha, Rect bounds) {
    final width = _thicknessOf(wear);
    if (width <= 0) return null;
    if (_patternOf(wear.stroke) != null) _missing.add('patterns on lines');
    return _paintOf(wear.stroke, alpha, bounds)
      ?..style = PaintingStyle.stroke
      ..strokeWidth = width
      ..strokeCap = wear.cap
      ..strokeJoin = wear.join
      ..strokeMiterLimit = wear.miter;
  }

  Path _dashedLike(Path shape, Wearing wear, double thick) {
    if (wear.dashes.isEmpty) return shape;
    _step(wear.dashes.length ~/ 8);
    final sides = [for (final one in wear.dashes) lengthOf(one, whole: _slope, letter: wear.letter) ?? -1.0];
    final round = sides.fold(0.0, (sum, one) => sum + one);
    if (sides.isEmpty || sides.any((one) => one < 0) || round <= 0) return shape;
    final long = shape.computeMetrics().fold(0.0, (sum, one) => sum + one.length), pieces = long / round * sides.length;
    // Pieces of a thick line that lie side by side are slow to paint.
    final count = pieces * (1 + 50 * thick * _sizeOf(_canvas) / _place.longestSide);
    if (!count.isFinite || _dashes + count > _mostDashes) {
      _missing.add('some very fine dashes');
      return shape;
    }
    _dashes += count.ceil();
    return dashed(shape, sides.length.isOdd ? [...sides, ...sides] : sides, start: lengthOf(wear.dashStart, whole: _slope, letter: wear.letter) ?? 0);
  }

  // ---- Signs at the ends and corners of lines, such as arrows.

  /// A sign has no signs of its own.
  bool _isMark = false;

  Part? _markOf(String? id) {
    final part = _ids[id];
    return part?.name == 'marker' ? part : null;
  }

  bool _hasMarks(Wearing wear) => !_isMark && (_markOf(wear.markStart) ?? _markOf(wear.markMiddle) ?? _markOf(wear.markEnd)) != null;

  void _drawMarks(Part part, Wearing wear) {
    final corners = <Corner>[];
    switch (part.name) {
      case 'path':
        final drawing = part.values['d'] ?? '';
        _stepAlong(part, drawing);
        readPath(drawing, onCorner: corners.add);
      case 'line' || 'polyline' || 'polygon':
        double at(String name, double whole) => lengthOf(part.values[name], whole: whole, letter: wear.letter) ?? 0;
        final isLine = part.name == 'line';
        if (!isLine) _stepAlong(part, part.values['points'] ?? '');
        final numbers = isLine ? [at('x1', _view.width), at('y1', _view.height), at('x2', _view.width), at('y2', _view.height)] : numbersIn(part.values['points'] ?? '');
        if (numbers.length < 4) return;
        // The same as a path.
        final points = [for (var i = 0; i + 1 < numbers.length; i += 2) '${numbers[i]} ${numbers[i + 1]}'].join('L');
        readPath('M$points${part.name == 'polygon' ? 'z' : ''}', onCorner: corners.add);
    }
    if (corners.isEmpty) return;
    for (final (i, corner) in corners.indexed) {
      // The only one of a path is its start and its end.
      if (i == 0) _drawMark(_markOf(wear.markStart), corner, wear, isStart: true);
      if (i > 0 && i < corners.length - 1) _drawMark(_markOf(wear.markMiddle), corner, wear);
      if (i == corners.length - 1) _drawMark(_markOf(wear.markEnd), corner, wear);
    }
  }

  void _drawMark(Part? mark, Corner corner, Wearing by, {bool isStart = false}) {
    if (mark == null) return;
    _step(5);
    final look = _lookOf(mark, Wearing()..contextFill = by.fill..contextStroke = by.stroke), values = mark.values, box = _boxOf(mark);
    double side(String name) => max(0, lengthOf(values[name], letter: by.letter) ?? 3);
    final width = side('markerWidth'), height = side('markerHeight'), scale = values['markerUnits'] == 'userSpaceOnUse' ? 1.0 : _thicknessOf(by);
    if (width == 0 || height == 0 || scale <= 0 || look.own['display'] == 'none') return;
    final turn = box == null ? Turn.none : _into(box, Size(width, height), values['preserveAspectRatio']).$1;
    double at(String name, double start, double whole) => switch (values[name]) {
      'left' || 'top' => start, 'center' => start + whole / 2, 'right' || 'bottom' => start + whole, final text => lengthOf(text, whole: whole) ?? 0,
    };
    final x = at('refX', box?.left ?? 0, box?.width ?? width), y = at('refY', box?.top ?? 0, box?.height ?? height), orient = values['orient'] ?? '0';
    final radians = !orient.startsWith('auto') ? (numbersIn(orient).firstOrNull ?? 0) * pi / 180
        : _wayAt(corner) + (isStart && orient == 'auto-start-reverse' ? pi : 0);
    final before = _view, alphaNow = _alpha;
    _isMark = true;
    _canvas
      ..save()
      ..translate(corner.at.dx, corner.at.dy)
      ..rotate(radians)
      ..scale(scale)
      ..translate(-(turn.a * x + turn.e), -(turn.d * y + turn.f));
    if (look.own['overflow'] != 'visible' && look.own['overflow'] != 'auto') _clipTo(Offset.zero & Size(width, height));
    _canvas.transform(turn.matrix);
    _view = box?.size ?? Size(width, height);
    for (final one in mark.parts) {
      _draw(one, look.wear);
    }
    _canvas.restore();
    _view = before;
    _alpha = alphaNow;
    _isMark = false;
  }

  /// In the middle between where a line comes from and where it goes to, in radians.
  static double _wayAt(Corner corner) {
    final one = corner.before ?? corner.after, other = corner.after ?? corner.before;
    if (one == null || other == null) return 0;
    final sum = one / one.distance + other / other.distance;
    // It goes back the way it came.
    return sum.distance < 1e-6 ? one.direction + pi / 2 : sum.direction;
  }

  // ---- What it is painted with.

  Paint? _paintOf(Ink ink, double alpha, Rect bounds) {
    final paint = Paint();
    if (ink.id case final id?) {
      if (_fadeOf(id) case final fade?) {
        if (fade.colours.isEmpty) return null;
        final shader = fade.colours.length == 1 ? null : _shaderOf(fade, bounds);
        if (shader == null) return paint..color = fade.colours.last.withValues(alpha: fade.colours.last.a * alpha);
        return paint
          ..shader = shader
          ..color = Color.fromRGBO(0, 0, 0, alpha);
      }
      if (_ids[id] case final other? when other.name != 'pattern') _missing.add('a colour of a kind that is not known');
    }
    final colour = ink.colour;
    return colour == null ? null : (paint..color = colour.withValues(alpha: colour.a * alpha));
  }

  /// The values of a part and of those that it takes the rest from.
  (Map<String, String>, Part) _joined(Part part, bool Function(Part) hasInside) {
    final values = <String, String>{}, seen = <Part>{};
    Part? holder;
    for (Part? one = part; one != null; one = _shownBy(one)) {
      _step(1 + one.values.length ~/ 10 + one.parts.length ~/ 50);
      if (!seen.add(one)) throw _inItself;
      one.values.forEach((key, value) => values.putIfAbsent(key, () => value));
      if (holder == null && hasInside(one)) holder = one;
    }
    return (values, holder ?? part);
  }

  _Fade? _fadeOf(String id) => _fades.putIfAbsent(id, () {
    final part = _ids[id];
    if (part == null || part.name != 'linearGradient' && part.name != 'radialGradient') return null;
    final (values, holder) = _joined(part, (one) => one.parts.any((stop) => stop.name == 'stop'));
    final colours = <Color>[], stops = <double>[];
    for (final stop in holder.parts) {
      if (stop.name != 'stop') continue;
      _step();
      final look = _lookOf(stop, Wearing()), said = look.own['stop-color'] ?? '#000';
      final colour = (Wearing.of(look.wear)..put('fill', said)).fill.colour ?? const Color(0xff000000);
      final alpha = (lengthOf(look.own['stop-opacity'], whole: 1) ?? 1).clamp(0.0, 1.0);
      final at = max(stops.lastOrNull ?? 0.0, (lengthOf(stop.values['offset'], whole: 1) ?? 0).clamp(0.0, 1.0));
      final own = colour.withValues(alpha: colour.a * alpha);
      // Between two colours that let through more and less, it goes on as the web does it: each by itself.
      if (holder.parts.length < 100 && colours.isNotEmpty && colours.last.a != own.a && at > stops.last) {
        final from = colours.last, start = stops.last;
        _step();
        for (var i = 1; i < 12; i++) {
          double part(double a, double b) => a + (b - a) * i / 12;
          colours.add(Color.from(alpha: part(from.a, own.a), red: part(from.r, own.r), green: part(from.g, own.g), blue: part(from.b, own.b)));
          stops.add(part(start, at));
        }
      }
      colours.add(own);
      stops.add(at);
    }
    return (kind: part.name, values: values, colours: colours, stops: stops);
  });

  ui.Gradient? _shaderOf(_Fade fade, Rect bounds) {
    final values = fade.values, isOwn = values['gradientUnits'] == 'userSpaceOnUse';
    _step(fade.stops.length ~/ 10);
    if (!isOwn && bounds.isEmpty) return null;
    final whole = isOwn ? _view : const Size(1, 1);
    double x(String name, String other) => lengthOf(values[name] ?? other, whole: whole.width) ?? 0;
    double y(String name, String other) => lengthOf(values[name] ?? other, whole: whole.height) ?? 0;
    var turn = _turnIn(values['gradientTransform']);
    if (!isOwn) turn = Turn(bounds.width, 0, 0, bounds.height, bounds.left, bounds.top).after(turn);
    if (turn.isFlat) return null;
    final tile = switch (values['spreadMethod']) { 'reflect' => TileMode.mirror, 'repeat' => TileMode.repeated, _ => TileMode.clamp };
    if (fade.kind == 'linearGradient') {
      final from = Offset(x('x1', '0%'), y('y1', '0%')), to = Offset(x('x2', '100%'), y('y2', '0%'));
      return from == to ? null : ui.Gradient.linear(from, to, fade.colours, fade.stops, tile, turn.matrix);
    }
    final slope = isOwn ? _slope : 1.0, radius = lengthOf(values['r'] ?? '50%', whole: slope) ?? 0, middle = Offset(x('cx', '50%'), y('cy', '50%'));
    if (radius <= 0) return null;
    var focus = Offset(values['fx'] == null ? middle.dx : x('fx', '0'), values['fy'] == null ? middle.dy : y('fy', '0'));
    final away = focus - middle;
    // It has to be in the circle.
    if (away.distance > 0.99 * radius) focus = middle + away * (0.99 * radius / away.distance);
    return ui.Gradient.radial(middle, radius, fade.colours, fade.stops, tile, turn.matrix, focus == middle ? null : focus);
  }

  Part? _patternOf(Ink ink) {
    final part = ink.id == null ? null : _ids[ink.id];
    return part?.name == 'pattern' ? part : null;
  }

  /// Fills a shape with one small drawing again and again, as Matplotlib does for its hatches.
  void _tile(Part part, Path shape, Rect bounds, double alpha) {
    if (!_open.add(part)) throw _inItself;
    final (values, holder) = _joined(part, (one) => one.parts.isNotEmpty);
    final isOwn = values['patternUnits'] == 'userSpaceOnUse', whole = isOwn ? _view : const Size(1, 1);
    double x(String name) => (lengthOf(values[name], whole: whole.width) ?? 0) * (isOwn ? 1 : bounds.width);
    double y(String name) => (lengthOf(values[name], whole: whole.height) ?? 0) * (isOwn ? 1 : bounds.height);
    final width = x('width'), height = y('height'), left = x('x') + (isOwn ? 0 : bounds.left), top = y('y') + (isOwn ? 0 : bounds.top);
    final turn = _turnIn(values['patternTransform']);
    if (width > 0 && height > 0 && !turn.isFlat) {
      // Which tiles are needed: where the corners of the shape are in the pattern.
      final back = turn.back;
      final corners = [
        for (final one in [bounds.topLeft, bounds.topRight, bounds.bottomLeft, bounds.bottomRight])
          Offset(back.a * one.dx + back.c * one.dy + back.e, back.b * one.dx + back.d * one.dy + back.f),
      ];
      int at(double value) => value.isFinite ? value.floor().clamp(-1000000000, 1000000000) : 0;
      final fromX = at((corners.map((one) => one.dx).reduce(min) - left) / width), toX = at((corners.map((one) => one.dx).reduce(max) - left) / width);
      final fromY = at((corners.map((one) => one.dy).reduce(min) - top) / height), toY = at((corners.map((one) => one.dy).reduce(max) - top) / height);
      final count = (toX - fromX + 1) * (toY - fromY + 1);
      if (count > 5000 || _tiles + count > _mostTiles) {
        _missing.add('a very fine pattern');
      } else {
        _tiles += count;
        final before = _view, box = _boxOf(holder), alphaNow = _alpha, placeNow = _place, pointNow = _point;
        final coveredNow = _covered, seenNow = _seen, inkedNow = _inked, workNow = _work;
        final size = _sizeOf(_canvas) * turn.size;
        final wear = _lookOf(holder, Wearing()).wear;
        final behind = box == null && values['patternContentUnits'] != 'objectBoundingBox' ? _behind(holder, wear, Size(width, height)) : null;
        _place = Size(width, height);
        _point /= max(1e-6, size);
        final tile = _record(() {
          // An edge that is not smooth, because the next one would show through between two of them.
          _canvas.clipRect(Offset.zero & Size(width, height), doAntiAlias: false);
          if (box != null) {
            _canvas.transform(_into(box, Size(width, height), values['preserveAspectRatio']).$1.matrix);
          } else if (values['patternContentUnits'] == 'objectBoundingBox') {
            _canvas.scale(bounds.width, bounds.height);
          }
          for (final one in holder.parts.skip(behind == null ? 0 : 1)) {
            _draw(one, wear);
          }
        });
        _view = before;
        _alpha = alphaNow;
        _place = placeNow;
        _point = pointNow;
        // Each tile paints all that is in it.
        _step((_work - workNow) * count ~/ 8);
        final all = (_covered - coveredNow) * count * size * size;
        _covered = coveredNow;
        _seen = seenNow;
        _spend(all);
        _inked = inkedNow;
        _cover(bounds, 0.25, path: shape);
        _ink(bounds);
        _pieces.add(tile);
        _canvas.save();
        _clip(shape);
        if (alpha < 1) _canvas.saveLayer(null, Paint()..color = Color.fromRGBO(0, 0, 0, alpha));
        if (behind != null) _canvas.drawColor(behind, BlendMode.srcOver);
        _canvas.transform(turn.matrix);
        for (var row = fromY; row <= toY; row++) {
          for (var column = fromX; column <= toX; column++) {
            _canvas
              ..save()
              ..translate(left + column * width, top + row * height)
              ..drawPicture(tile)
              ..restore();
          }
        }
        if (alpha < 1) _canvas.restore();
        _canvas.restore();
        _painted++;
      }
    }
    _open.remove(part);
  }

  /// The colour that a pattern has everywhere, if it starts with a rectangle of its size, as those of
  /// Matplotlib do. Tile by tile, the edges of two of them would show.
  Color? _behind(Part pattern, Wearing around, Size tile) {
    final part = pattern.parts.firstOrNull;
    if (part == null || part.name != 'rect') return null;
    final (:wear, :own) = _lookOf(part, around);
    if (own.isNotEmpty || _isInk(wear.stroke, wear.strokeAlpha) || !wear.isVisible || wear.fill.id != null || !_isInk(wear.fill, wear.fillAlpha)) return null;
    final bounds = _pathOf(part, wear)?.getBounds();
    final isWhole = bounds != null && part.values['rx'] == null && part.values['ry'] == null &&
        bounds.left <= 0 && bounds.top <= 0 && bounds.right >= tile.width && bounds.bottom >= tile.height;
    final colour = wear.fill.colour!;
    return isWhole ? colour.withValues(alpha: colour.a * wear.fillAlpha) : null;
  }

  // ---- Clips.

  /// So many corners can two shapes have that are put together. More of them can take minutes when they cross each other often.
  static const _mostJoined = 100;
  final _joining = Stopwatch();

  /// `null` when that would take too long.
  Path? _join(PathOperation how, Path one, Path other) {
    final corners = _cornersOf(one) + _cornersOf(other);
    if (corners > _mostJoined || _joining.elapsedMilliseconds > 300) return null;
    _step(10);
    _joining.start();
    try {
      return _count(Path.combine(how, one, other), corners);
    } finally {
      _joining.stop();
    }
  }

  /// All of these are clips on each other. `null` when there is none with this name. Nothing shows in an empty one.
  List<Path>? _clipOf(String id, Rect Function()? boundsOf) {
    final part = _ids[id];
    if (part == null || part.name != 'clipPath') return null;
    if (_clips.containsKey(id)) {
      _step(_lettersOf[id]! ~/ 20);
      return _clips[id];
    }
    if (!_open.add(part)) throw _inItself;
    final look = _lookOf(part, Wearing()), isBySize = part.values['clipPathUnits'] == 'objectBoundingBox';
    final lettersNow = _letters;
    // `isRound` when it goes around once, in the direction of the clock.
    final shapes = <({Path path, List<Path> inner, bool isRound})>[];
    void add(Part one, Wearing around, Turn turn) {
      _step();
      final Part shape;
      if (one.name == 'use') {
        final shown = _shownBy(one);
        if (shown == null) return;
        final (:wear, :own) = _lookOf(one, around);
        turn = turn.after(_turnIn(own['transform'])).after(Turn.move(_across(one, 'x', wear) ?? 0, _down(one, 'y', wear) ?? 0));
        (shape, around) = (shown, wear);
      } else {
        shape = one;
      }
      if (!_shapes.contains(shape.name)) {
        if (!_silent.contains(shape.name)) _missing.add('a clip of a kind that is not known');
        return;
      }
      final (:wear, :own) = _lookOf(shape, around);
      // A line has no inside.
      if (own['display'] == 'none' || !wear.isVisible || shape.name == 'line') return;
      final path = _pathOf(shape, wear), ownTurn = turn.after(_turnIn(own['transform']));
      if (path == null || ownTurn.isFlat) return;
      Path into(Path path) => _count(path.transform(ownTurn.matrix), _cornersOf(path));
      final isRound = const {'rect', 'circle', 'ellipse'}.contains(shape.name) && ownTurn.a * ownTurn.d > ownTurn.b * ownTurn.c;
      final placed = into(path)..fillType = wear.isClipEvenOdd && !isRound ? PathFillType.evenOdd : PathFillType.nonZero;
      final inner = switch (idIn(own['clip-path'])) { null => null, final inner => _clipOf(inner, path.getBounds) };
      shapes.add((path: placed, inner: [...?inner?.map(into)], isRound: isRound));
    }

    var turn = _turnIn(look.own['transform']);
    if (isBySize) {
      final bounds = boundsOf?.call();
      if (bounds == null) {
        _missing.add('a clip by the size of a group');
        _open.remove(part);
        return null;
      }
      turn = turn.after(Turn(bounds.width, 0, 0, bounds.height, bounds.left, bounds.top));
    }
    for (final one in part.parts) {
      add(one, look.wear, turn);
    }
    final whole = switch (shapes) { [] => [Path()], [(:final path, :final inner, isRound: _)] => [path, ...inner], _ => _together(shapes) };
    final outer = switch (idIn(look.own['clip-path'])) { null => null, final outer => _clipOf(outer, boundsOf) };
    final clips = whole == null && outer == null ? null : [...?whole, ...?outer];
    if (whole == null) _missing.add('a clip of many corners');
    // Each can be in the next, and then grows with it.
    _step((clips?.length ?? 0) ~/ 2);
    _open.remove(part);
    if (!isBySize) {
      _clips[id] = clips;
      _lettersOf[id] = _letters - lettersNow + 10 * (clips?.length ?? 0);
    }
    return clips;
  }

  /// Several shapes as one. `null` when that would take too long.
  List<Path>? _together(List<({Path path, List<Path> inner, bool isRound})> shapes) {
    final whole = Path(), places = <Rect>[];
    var corners = 0, areRound = true;
    Path? joined;
    for (final (:path, :inner, :isRound) in shapes) {
      Path? own = path;
      for (final one in inner) {
        own = own == null ? null : _join(PathOperation.intersect, own, one);
      }
      if (own == null) return null;
      _step(places.length ~/ 20);
      final bounds = own.getBounds(), isOnRound = areRound && isRound && inner.isEmpty;
      // Those that go around in the same direction can lie on each other, and any others beside each other.
      if (joined == null && (isOnRound || places.isEmpty || own.fillType == whole.fillType && !places.any(bounds.overlaps))) {
        if (places.isEmpty) whole.fillType = own.fillType;
        whole.addPath(own, Offset.zero);
        corners += _cornersOf(own);
        areRound = isOnRound;
      } else {
        joined = _join(PathOperation.union, joined ?? _count(whole, corners), own);
        if (joined == null) return null;
      }
      places.add(bounds);
    }
    return [joined ?? _count(whole, corners)];
  }

  // ---- Masks.

  /// The part of a layer that a mask or a filter is for. `null` when that needs the size of a group, which nobody knows.
  Rect? _regionOf(Part part, String units, Rect? bounds) {
    final isOwn = part.values[units] == 'userSpaceOnUse';
    if (!isOwn && bounds == null) return null;
    final whole = isOwn ? _view : const Size(1, 1);
    double at(String name, String other, double whole) => lengthOf(part.values[name] ?? other, whole: whole) ?? 0;
    final region = Rect.fromLTWH(
      at('x', '-10%', whole.width), at('y', '-10%', whole.height), max(0, at('width', '120%', whole.width)), max(0, at('height', '120%', whole.height)),
    );
    if (isOwn) return region;
    return Rect.fromLTWH(bounds!.left + region.left * bounds.width, bounds.top + region.top * bounds.height, region.width * bounds.width, region.height * bounds.height);
  }

  /// How bright a colour is, as how much shows.
  static const _bright = ColorFilter.matrix([0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0.2125, 0.7154, 0.0721, 0, 0]);

  /// Takes away from the layer that is painted now what a mask does not show.
  void _hide(Part mask, Rect? bounds, Rect? size) {
    if (!_open.add(mask)) throw _inItself;
    final isAlpha = _lookOf(mask, Wearing()).own['mask-type'] == 'alpha', region = _regionOf(mask, 'maskUnits', bounds);
    final paint = Paint()..blendMode = BlendMode.dstIn;
    if (!isAlpha) paint.colorFilter = _bright;
    _cover(size ?? _all, 4, isLayer: true);
    _deepest = max(_deepest, ++_nested);
    _canvas
      ..saveLayer(null, paint)
      ..save();
    // What lets through is as bright as on black.
    if (!isAlpha) _canvas.drawColor(const Color(0xff000000), BlendMode.src);
    if (region != null) _clipTo(region);
    final isBySize = mask.values['maskContentUnits'] == 'objectBoundingBox';
    if (isBySize && bounds != null) _canvas.transform(Turn(bounds.width, 0, 0, bounds.height, bounds.left, bounds.top).matrix);
    if (isBySize && bounds == null) _missing.add('a mask by the size of a group');
    _around(mask, Wearing(), (look) {
      for (final one in mask.parts) {
        _draw(one, look.wear);
      }
    });
    _canvas
      ..restore()
      ..restore();
    _nested--;
    _open.remove(mask);
  }

  // ---- Filters.

  /// Keeps what is painted from now on, until the function that it gives is called. `inked` is where something is.
  ({Made made, Rect? inked}) Function() _keep() {
    final outer = _canvas, turn = _turnOf(outer), recorder = ui.PictureRecorder();
    final work = _work, covered = _covered, nested = _nested, deepest = _deepest, outerInk = _inked;
    // As large as it will be, for all that depends on its size.
    _canvas = Canvas(recorder)..transform(turn.matrix);
    _deepest = nested;
    _inked = null;
    return () {
      final inked = _inked;
      _inked = outerInk;
      _canvas = outer;
      final picture = recorder.endRecording(), workOfIt = _work - work, coveredByIt = _covered - covered, deep = _deepest - nested;
      _pieces.add(picture);
      _deepest = max(deepest, _deepest);
      // It was counted once, and can be painted more often or never.
      _covered = covered;
      final Made made = (cost: 1, deep: deep, paint: (canvas, _) {
        // To paint it again is much less than to read it.
        _step(1 + workOfIt ~/ 8);
        _spend(coveredByIt);
        if (turn.isFlat) return;
        canvas
          ..save()
          ..transform(turn.back.matrix)
          ..drawPicture(picture)
          ..restore();
      });
      return (made: made, inked: inked);
    };
  }

  /// The steps of each filter, and how much work it is to read them once more.
  final _steps = <Part, ({List<Part> steps, int work, Around? reach})>{};
  ({List<Part> steps, int work, Around? reach}) _stepsOf(Part filter) => _steps[filter] ??= () {
    final all = _joined(filter, (one) => one.parts.any((step) => step.name.startsWith('fe'))).$2.parts;
    final steps = all.where((one) => one.name.startsWith('fe')).take(mostSteps + 1).toList();
    int long(Part one) => one.values.entries.fold(0, (sum, value) => value.key == 'style' ? sum : sum + value.value.length);
    // Such a one is not painted.
    if (steps.length > mostSteps) return (steps: steps, reach: null, work: 1);
    return (steps: steps, reach: reachOf(steps), work: steps.fold(0, (sum, one) => sum + 1 + one.parts.length ~/ 5 + long(one) ~/ 50));
  }();

  /// Everything painted until the function that it gives is called goes through a filter.
  void Function() _filter(Part part, Rect Function()? boundsOf) {
    if (!_open.add(part)) throw _inItself;
    _open.remove(part);
    final done = _keep();
    return () {
      final (made: source, :inked) = done();
      final region = _regionOf(part, 'filterUnits', boundsOf?.call());
      final (:steps, :work, :reach) = _stepsOf(part);
      _step(work);
      if (!_open.add(part)) throw _inItself;
      final place = reach == null || !_isUpright ? region : _within(region, inked, reach);
      if (place != null && place.isEmpty) {
        _open.remove(part);
        return;
      }
      final made = filtered(
        steps, part, widest: 500 * _point / max(1e-6, _sizeOf(_canvas)), source: source, pictureOf: _shownIn, region: region, said: (one) => _saidOf(one).own, onStep: _step,
        // What is slanted is painted upright first, on a larger place.
        onLayer: (weight, beyond) => _cover(place ?? _all, _isUpright ? weight : 3 * weight, beyond: beyond, isLayer: true),
      );
      _open.remove(part);
      final layers = made?.cost ?? 0;
      place == null ? _layers += max(0, layers - 1) : _smallLayers += layers;
      if (made == null || _layers > _mostLayers || _smallLayers > _mostSmallLayers || _nested + made.deep > _mostNested) {
        _missing.add('filters');
        if (inked != null) _inked = _inked?.expandToInclude(inked) ?? inked;
        return source.paint(_canvas, (across: 0, down: 0));
      }
      _deepest = max(_deepest, _nested + made.deep);
      _canvas.save();
      if (place != null) _clipTo(place);
      _ink(place ?? _all);
      made.paint(_canvas, (across: 0, down: 0));
      _canvas.restore();
    };
  }

  /// The part of `region` in which something can be, `reach` around what is on the screen in `inked`. A layer that is
  /// as large as what is in it is as much less work.
  Rect? _within(Rect? region, Rect? inked, Around reach) {
    if (inked == null) return Rect.zero;
    final turn = _turnOf(_canvas);
    if (!inked.isFinite || turn.isFlat) return region;
    final own = turn.back.around(inked.inflate(2)), place = Rect.fromLTRB(own.left - reach.across, own.top - reach.down, own.right + reach.across, own.bottom + reach.down);
    return !place.isFinite ? region : region == null ? place : place.intersect(region);
  }

  /// A part of the file as one step of a filter. Cairo puts whole plots together like this.
  Made? _shownIn(Part image) {
    final shown = _shownBy(image), wear = Wearing();
    if (shown == null) return null;
    final place = Offset(_across(image, 'x', wear) ?? 0, _down(image, 'y', wear) ?? 0), done = _keep();
    final width = _across(image, 'width', wear), height = _down(image, 'height', wear);
    if (width != null && height != null) _clipTo(place & Size(max(0, width), max(0, height)));
    _canvas.translate(place.dx, place.dy);
    _draw(shown, wear);
    return done().made;
  }

  // ---- Pictures.

  void _drawImage(Part part, Wearing around) => _around(part, around, isOne: (_) => true, (look) {
    final image = images[part.values['href']], wear = look.wear;
    if (image == null || !wear.isVisible) return;
    final own = Size(image.width.toDouble(), image.height.toDouble()), wide = _across(part, 'width', wear), high = _down(part, 'height', wear);
    final place = Offset(_across(part, 'x', wear) ?? 0, _down(part, 'y', wear) ?? 0) &
        Size(wide ?? (high == null ? own.width : high * own.aspectRatio), high ?? (wide == null ? own.height : wide / own.aspectRatio));
    if (place.isEmpty) return;
    final (turn, isSlice) = _into(Offset.zero & own, place.size, part.values['preserveAspectRatio']);
    final size = _sizeOf(_canvas) * turn.size;
    final quality = wear.isSharp ? FilterQuality.none : size < 0.7 ? FilterQuality.medium : FilterQuality.low;
    _cover(place, (_isUpright ? 1 : 2) * switch (quality) { FilterQuality.none => 2.5, FilterQuality.low => 5.0, _ => 10.0 });
    // Smaller ones of a large one are made each time.
    if (quality == FilterQuality.medium && image.width * image.height > 1000000) _spend((image.width * image.height > 8000000 ? image.width * image.height / 4 : 40000) * _point * _point);
    _ink(place);
    _canvas.save();
    if (isSlice) _clipTo(place);
    _canvas
      ..translate(place.left, place.top)
      ..transform(turn.matrix)
      ..drawImage(image, Offset.zero, Paint()
        ..color = Color.fromRGBO(0, 0, 0, _alpha)
        ..filterQuality = quality)
      ..restore();
    _painted++;
  });

  // ---- Words.

  void _drawText(Part part, Wearing around) => _around(
    part, around,
    isOne: (look) => !(_isInk(look.wear.fill, look.wear.fillAlpha) && _isInk(look.wear.stroke, look.wear.strokeAlpha)),
    (look) {
      final runs = <_Run>[];
      _collect(part, look.wear, runs, _Pen());
      // A space at the end is not there.
      for (var i = runs.length - 1; i >= 0 && !runs[i].wear.keepsSpaces; i--) {
        runs[i].text = runs[i].text.trimRight();
        if (runs[i].text.isNotEmpty) break;
      }
      var x = 0.0, y = 0.0;
      for (var from = 0; from < runs.length;) {
        // What belongs together goes until the next that has its own place.
        var to = from + 1;
        while (to < runs.length && runs[to].x == null && runs[to].y == null) {
          to++;
        }
        x = runs[from].x ?? x;
        y = runs[from].y ?? y;
        final group = runs.sublist(from, to), words = [for (final run in group) _Words(run)];
        final width = [for (final (i, one) in words.indexed) one.width + group[i].dx].fold(0.0, (sum, one) => sum + one);
        x -= switch (group.first.wear.anchor) { 'middle' => width / 2, 'end' => width, _ => 0 };
        for (final (i, one) in words.indexed) {
          x += group[i].dx;
          y += group[i].dy;
          _paintWords(one, Offset(x, y));
          x += one.width;
        }
        from = to;
      }
    },
  );

  void _paintWords(_Words words, Offset at) {
    final wear = words.run.wear;
    if (!wear.isVisible || words.run.text.trim().isEmpty) return;
    final bounds = Rect.fromLTWH(at.dx, at.dy - words.up, words.width, words.height);
    for (final isLine in [false, true]) {
      final ink = isLine ? wear.stroke : wear.fill, alpha = (isLine ? wear.strokeAlpha : wear.fillAlpha) * _alpha;
      if (!_isInk(ink, alpha)) continue;
      if (_patternOf(ink) != null) _missing.add('patterns on words');
      final paint = isLine ? _strokeOf(wear, alpha, bounds) : _paintOf(ink, alpha, bounds);
      if (paint == null) continue;
      // Around letters, one that is much thicker than they are takes seconds.
      if (isLine && paint.strokeWidth > 10 * wear.letter) {
        _missing.add('a line that is far too large');
        continue;
      }
      _painted++;
      _cover(Offset.zero & Size(wear.letter * 0.6, wear.letter), _weightOf(paint, ink) * words.run.text.length, line: isLine ? paint.strokeWidth : null);
      // A letter can reach out of its place.
      _ink(bounds, 2 * wear.letter + (isLine ? paint.strokeWidth * max(1, paint.strokeMiterLimit) : 0));
      words.paint(_canvas, at, paint);
    }
  }

  static final _spaces = RegExp(r'[ \t\r\n]+'), _between = RegExp(r'[\s,]+');

  static const _longestRun = 5000;

  /// So many letters of a text can have places of their own.
  static const _mostPlaces = 2000;

  /// The places that a text says for its letters.
  List<String> _placesOf(Part part, String name) {
    final text = part.values[name];
    if (text == null) return const [];
    final places = text.substring(0, min(text.length, _mostPlaces * 20)).split(_between).take(_mostPlaces).toList();
    _step(text.length < 100 ? 0 : 1 + places.length ~/ 10);
    return places;
  }

  void _collect(Part part, Wearing wear, List<_Run> runs, _Pen pen) {
    List<double> places(String name, double whole) => [
      for (final one in _placesOf(part, name)) ?lengthOf(one, whole: whole, letter: wear.letter),
    ];
    final x = places('x', _view.width), y = places('y', _view.height), dx = places('dx', _view.width), dy = places('dy', _view.height);
    if (part.values['rotate'] != null) _missing.add('letters that are turned one by one');
    pen.x = x.firstOrNull ?? pen.x;
    pen.y = y.firstOrNull ?? pen.y;
    pen.dx += dx.firstOrNull ?? 0;
    pen.dy += dy.firstOrNull ?? 0;
    final each = [x, y, dx, dy].map((one) => one.length).reduce(max);
    var place = 0;
    void add(String text) {
      if (text.isEmpty) return;
      if (text.length > _longestRun) {
        _missing.add('some of its many words');
        text = text.substring(0, _longestRun);
      }
      // Letters that go to the right and to the left, and marks on each other, take longer the more there are.
      _step(20 + text.length ~/ 4 + text.length * text.length ~/ 5000);
      runs.add(_Run(text, wear, pen.x, pen.y, pen.dx, pen.dy));
      pen
        ..x = null
        ..y = null
        ..dx = 0
        ..dy = 0;
    }

    for (final one in part.inside) {
      switch (one) {
        case String():
          _step(one.length ~/ 100);
          var text = one.replaceAll(wear.keepsSpaces ? RegExp(r'[\t\r\n]') : _spaces, ' ');
          if (!wear.keepsSpaces && pen.isAfterSpace) text = text.trimLeft();
          if (text.isEmpty) continue;
          pen.isAfterSpace = text.endsWith(' ');
          if (each <= 1) {
            add(text);
            continue;
          }
          // Each letter has a place of its own, as far as there are places.
          final letters = text.runes.toList();
          for (var i = 0; i < letters.length; i++, place++) {
            if (place > 0) {
              if (place < x.length) pen.x = x[place];
              if (place < y.length) pen.y = y[place];
              if (place < dx.length) pen.dx += dx[place];
              if (place < dy.length) pen.dy += dy[place];
            }
            if (place >= each - 1) {
              add(String.fromCharCodes(letters.skip(i)));
              place += letters.length - i;
              break;
            }
            add(String.fromCharCode(letters[i]));
          }
        case Part(name: 'tspan' || 'a'):
          _step();
          final look = _lookOf(one, wear);
          if (look.own['display'] != 'none') _collect(one, look.wear, runs, pen);
        case Part(name: 'textPath'):
          _missing.add('words along a line');
        case Part(name: 'title' || 'desc' || 'metadata'):
          break;
        case Part():
          _missing.add('some words');
      }
    }
  }
}

/// Where the next words go, if a part said so before there were any.
class _Pen {
  double? x, y;
  double dx = 0, dy = 0;
  bool isAfterSpace = true;
}

class _Run {
  _Run(this.text, this.wear, this.x, this.y, this.dx, this.dy);
  String text;
  final Wearing wear;
  final double? x, y;
  final double dx, dy;
}

/// The words of a run in their letters.
class _Words {
  _Words(this.run) {
    final painter = _painterOf(null, _scale);
    width = painter.width / _scale;
    height = painter.height / _scale;
    final base = painter.computeDistanceToActualBaseline(TextBaseline.alphabetic) / _scale, letter = run.wear.letter;
    up = switch (run.wear.line) {
      'middle' => base - letter * 0.27,
      'central' => height / 2,
      'hanging' => base - letter * 0.75,
      'text-before-edge' || 'text-top' || 'before-edge' => 0,
      'text-after-edge' || 'text-bottom' || 'after-edge' || 'ideographic' => height,
      _ => base,
    };
    painter.dispose();
  }

  final _Run run;
  late final double width, height;

  /// From the line at `y` to the top.
  late final double up;

  /// Small letters are set larger and painted smaller. Their places would be rounded otherwise.
  double get _scale => run.wear.letter < 16 ? 16 / max(run.wear.letter, 0.001) : 1;

  static const _usual = {
    'serif': ['Times New Roman', 'Times', 'Liberation Serif', 'Noto Serif', 'DejaVu Serif'],
    'sans-serif': ['Arial', 'Helvetica', 'Liberation Sans', 'Noto Sans', 'DejaVu Sans', Fonts.text],
    'monospace': [Fonts.code, ...Fonts.otherCode],
    'system-ui': [Fonts.text],
  };

  TextPainter _painterOf(Paint? paint, double scale) {
    final wear = run.wear, families = [for (final one in wear.families) ...(_usual[one.toLowerCase()] ?? [one]), Fonts.text, ...Fonts.others];
    return TextPainter(
      textDirection: TextDirection.ltr, maxLines: 1,
      text: TextSpan(text: run.text, style: TextStyle(
        fontFamily: families.first, fontFamilyFallback: families.sublist(1), fontSize: min(wear.letter * scale, 100000), foreground: paint,
        fontWeight: FontWeight(wear.weight), fontStyle: wear.isSlanted ? FontStyle.italic : FontStyle.normal,
        letterSpacing: wear.between * scale, wordSpacing: wear.betweenWords * scale,
        decoration: wear.isUnderlined ? TextDecoration.underline : TextDecoration.none,
      )),
    )..layout();
  }

  void paint(Canvas canvas, Offset at, Paint paint) {
    // A colour that changes keeps to the places of the drawing.
    if (paint.shader != null) {
      final painter = _painterOf(paint, 1)..paint(canvas, at - Offset(0, up));
      return painter.dispose();
    }
    final painter = _painterOf(paint..strokeWidth *= _scale, _scale);
    canvas
      ..save()
      ..translate(at.dx, at.dy - up)
      ..scale(1 / _scale);
    painter.paint(canvas, Offset.zero);
    canvas.restore();
    painter.dispose();
  }
}
