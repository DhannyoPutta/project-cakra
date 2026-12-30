// A text with marked words, and images beside each other or with marked places and lines. The words
// and the images of a project are only shown: a text is never read as markup, and an image is only a
// picture.

import 'dart:math';
import 'dart:typed_data';
import 'dart:ui' as ui;

import 'package:flutter/rendering.dart';
import 'package:flutter/widgets.dart';

import '../../core/door.dart' show Signal, wordsOf;
import '../../look/theme.dart';
import '../../look/wear.dart';
import 'figure.dart';
import 'legend_view.dart';
import 'letters.dart';
import 'marked.dart';
import 'measures.dart';
import 'paper.dart';
import 'pieces.dart';
import 'plot.dart' show Box;
import 'pointing.dart';
import 'sheet.dart' show keyOf;
import 'words.dart' show valueWords;

/// The same as for a long text.
const _highest = 420.0;

/// Gives one image of a result. `what` changes whenever it can be another one.
typedef AskImage = ({Object what, Future<Uint8List> Function(String of, String? file, Signal signal) load});

Widget _named(List<Series> series, String kind, String legend, Paper paper, Widget child, {bool isLines = false}) => WithLegend(
  legend: legend,
  beside: [
    if (legend != 'none' && kind != '' && series.isNotEmpty)
      LegendView(
        names: [for (final one in series) (words: one.name, colour: one.colour, kind: isLines ? 'line' : null, isShown: null)], paper: paper, isBelow: legend == 'right',
      ),
  ],
  child: child,
);

class TextView extends StatefulWidget {
  const TextView({super.key, required this.text, required this.title});
  final MarkedText text;
  final String title;

  @override
  State<TextView> createState() => _TextViewState();
}

class _TextViewState extends State<TextView> {
  /// Where the letters are.
  final _words = GlobalKey();

  @override
  Widget build(BuildContext context) {
    final TextView(:text, :title) = widget;
    final look = Look.of(context), paper = paperOf(look.colours), series = text.series;
    // Each mark has some room at both ends, which counts as a letter each.
    const room = WidgetSpan(child: SizedBox(width: Gaps.xs, height: 1));
    final spans = <InlineSpan>[], marks = <({String at, int from, int to, Color back, Color edge})>[];
    var letters = 0;
    for (final (i, (text: words, :mark)) in text.pieces.indexed) {
      if (mark == null) {
        spans.add(TextSpan(text: words));
        letters += words.length;
      } else {
        final colour = series[mark.series].colour;
        spans.addAll([room, TextSpan(text: words), room]);
        marks.add((at: keyOf(i), from: letters, to: letters += words.length + 2, back: paper.show(paper.softOf(colour)), edge: paper.show(inkOf(colour))));
      }
    }
    final style = look.words(line: 2 * Fonts.size);
    return _named(series, text.kind, text.legend, paper, Pointing(
      of: text.json, words: 'Text: $title', keys: () => keysOfText(text), tell: (key) => tellText(text, key), most: _highest,
      builder: (context, _) => CustomPaint(painter: _MarksPainter(marks, _words, style), child: Text.rich(TextSpan(children: spans), key: _words, style: style)),
    ));
  }
}

/// Behind the marked words, on every line that they are on.
class _MarksPainter extends Pieced implements Places {
  _MarksPainter(this.marks, this.words, this.style);
  final List<({String at, int from, int to, Color back, Color edge})> marks;
  final GlobalKey words;
  final TextStyle style;

  /// From the top of the highest letter to the end of the lowest one.
  static double? _high;
  double get _letters => _high ??= () {
    final painter = TextPainter(text: TextSpan(text: 'Ag', style: TextStyle(fontFamily: style.fontFamily, fontSize: style.fontSize)), textDirection: TextDirection.ltr)..layout();
    final high = painter.height;
    painter.dispose();
    return high;
  }();

  RenderParagraph get _paragraph {
    late RenderParagraph found;
    void look(RenderObject one) => one is RenderParagraph ? found = one : one.visitChildren(look);
    look(words.currentContext!.findRenderObject()!);
    return found;
  }

  List<Rect> _boxesOf(int from, int to) {
    final lines = <Rect>[];
    for (final box in _paragraph.getBoxesForSelection(TextSelection(baseOffset: from, extentOffset: to), boxHeightStyle: ui.BoxHeightStyle.max)) {
      final rect = box.toRect();
      if (lines.isNotEmpty && (lines.last.top - rect.top).abs() < Fonts.size) {
        lines.last = lines.last.expandToInclude(rect);
      } else {
        lines.add(rect);
      }
    }
    return [for (final line in lines) Rect.fromLTRB(line.left, line.center.dy - _letters / 2 - Gaps.xs, line.right, line.center.dy + _letters / 2 + Gaps.xs + Shapes.lineChosen)];
  }

  @override
  List<Piece> get pieces => [
    for (final (at: _, :from, :to, :back, :edge) in marks)
      for (final Rect(:left, :top, :width, :height, :bottom) in _boxesOf(from, to)) ...[
        BoxPiece((x: left, y: top, wide: width, high: height), round: Shapes.roundBar, fill: back),
        BoxPiece((x: left, y: bottom - Shapes.lineChosen, wide: width, high: Shapes.lineChosen), fill: edge),
      ],
  ];

  @override
  String? keyAt(Offset at) => marks.where((mark) => _boxesOf(mark.from, mark.to).any((box) => box.contains(at))).firstOrNull?.at;

  @override
  Rect? placeOf(String key) {
    final mark = marks.where((mark) => mark.at == key).firstOrNull;
    return mark == null ? null : _boxesOf(mark.from, mark.to).reduce((all, one) => all.expandToInclude(one));
  }

  @override
  bool shouldRepaint(_MarksPainter old) => true;
}

class ImagesView extends StatelessWidget {
  const ImagesView({super.key, required this.images, required this.title, required this.ask});
  final Photos images;
  final String title;
  final AskImage ask;

  @override
  Widget build(BuildContext context) {
    final all = images, own = all.images, paper = paperOf(Look.of(context).colours);
    // Marks need all the room there is.
    final isGrid = own.length > 1 || all.series.isEmpty;
    return _named(all.series, all.kind, all.legend, paper, isLines: all.measure != null, Pointing(
      of: all.json, words: '${isGrid ? 'Images' : 'Image'}: $title', keys: () => keysOfImages(all), tell: (key) => tellImages(all, key),
      builder: (context, room) => isGrid ? _grid(context, own, room) : _Alone(all: all, image: own.first, ask: ask, wide: room, paper: paper),
    ));
  }

  /// At most four beside each other.
  Widget _grid(BuildContext context, List<Photo> own, double wide) {
    final look = Look.of(context), soft = look.words(size: Fonts.small, colour: look.colours.soft);
    final columns = max(1, (wide + Gaps.s) ~/ (max(64.0, wide / 4 - Gaps.s) + Gaps.s)), each = ((wide - (columns - 1) * Gaps.s) / columns).floorToDouble();
    return Wrap(
      spacing: Gaps.s, runSpacing: Gaps.s,
      children: [
        for (final (i, one) in own.indexed)
          SizedBox(
            width: each,
            child: Spoken(keyOf(i), child: Column(crossAxisAlignment: CrossAxisAlignment.stretch, mainAxisSize: MainAxisSize.min, children: [
              AspectRatio(aspectRatio: 6 / 5, child: Loaded(of: images.of, image: one, ask: ask)),
              Row(spacing: Gaps.xs, children: [
                Expanded(child: Text(one.name, maxLines: 1, overflow: TextOverflow.ellipsis, style: soft.copyWith(color: look.colours.text))),
                for (final said in one.said)
                  ConstrainedBox(constraints: BoxConstraints(maxWidth: 0.6 * each), child: Text(valueWords(said.value), maxLines: 1, overflow: TextOverflow.ellipsis, style: soft)),
              ]),
            ])),
          ),
      ],
    );
  }
}

/// One image as large as there is room, with its marked places or its lines.
class _Alone extends StatefulWidget {
  const _Alone({required this.all, required this.image, required this.ask, required this.wide, required this.paper});
  final Photos all;
  final Photo image;
  final AskImage ask;
  final double wide;
  final Paper paper;

  @override
  State<_Alone> createState() => _AloneState();
}

class _AloneState extends State<_Alone> {
  /// Before the image is there, nobody knows how many pixels it has.
  Size? _size;

  @override
  Widget build(BuildContext context) {
    final _Alone(:all, :image, :ask, :paper) = widget;
    final size = _size;
    final wide = size == null ? widget.wide : min(widget.wide, _highest * size.width / size.height), high = size == null ? null : wide * size.height / size.width;
    final picture = Loaded(of: all.of, image: image, ask: ask, onSize: (size) => setState(() => _size = size));
    if (size == null || high == null) return SizedBox(width: wide, child: AspectRatio(aspectRatio: 6 / 5, child: picture));
    final lines = image.lines;
    return SizedBox(
      width: wide, height: high,
      child: ClipRect(child: Stack(clipBehavior: Clip.none, children: [
        Positioned.fill(child: picture),
        if (lines != null)
          Positioned.fill(child: CustomPaint(painter: _LinesPainter(measuresOf(lines, all.measure, wide, (wide: size.width, high: size.height), paper), all.series, paper)))
        else
          ..._places(size, wide, high),
      ])),
    );
  }

  List<Widget> _places(Size size, double wide, double high) {
    final _Alone(:all, :image, :paper) = widget;
    final series = all.series, whole = all.unit == 'shares' ? const Size(1, 1) : size;
    return [
      for (final (:place, :at) in largestFirst(image))
        if (series[place.series] case final own)
          if ((place.left.clamp(0, whole.width) / whole.width * wide, place.top.clamp(0, whole.height) / whole.height * high) case (final left, final top))
            Positioned(
              left: left, top: top, width: max(0, place.right.clamp(0, whole.width) / whole.width * wide - left), height: max(0, place.bottom.clamp(0, whole.height) / whole.height * high - top),
              child: _PlaceView(
                words: all.kind == '' ? null : tagOf(place, series), at: keyOf(0, at), colour: own.colour, paper: paper,
                // Its name has no room above it there.
                isInside: place.top / whole.height < 0.12,
              ),
            ),
    ];
  }
}

class _PlaceView extends StatelessWidget {
  const _PlaceView({required this.words, required this.at, required this.colour, required this.paper, required this.isInside});
  final String? words;
  final String at, colour;
  final Paper paper;
  final bool isInside;

  @override
  Widget build(BuildContext context) {
    final edge = paper.show(inkOf(colour)), look = Look.of(context), tag = words;
    return Stack(clipBehavior: Clip.none, children: [
      Positioned.fill(child: Spoken(at, child: DecoratedBox(
        decoration: BoxDecoration(border: Border.all(color: edge, width: Shapes.lineChosen), borderRadius: BorderRadius.circular(Shapes.roundBar)),
      ))),
      if (tag != null)
        Positioned(
          left: isInside ? Shapes.lineChosen : 0, top: (isInside ? 1 : -9) * Shapes.lineChosen,
          child: Spoken(at, child: Container(
            constraints: const BoxConstraints(maxWidth: 160), padding: const EdgeInsets.symmetric(horizontal: Gaps.xs),
            decoration: BoxDecoration(color: edge, borderRadius: BorderRadius.circular(Shapes.roundBar)),
            child: Text(
              tag, maxLines: 1, overflow: TextOverflow.ellipsis,
              style: look.words(size: Fonts.small, line: Fonts.line, weight: Fonts.strong, colour: paper.show(paper.inkOn(colour))),
            ),
          )),
        ),
    ]);
  }
}

/// Lines over an image, each with its length.
class _LinesPainter extends Pieced implements Places {
  _LinesPainter(this.drawn, this.series, this.paper);
  final ({List<MeasuredLine> all, MeasureBar? bar}) drawn;
  final List<Series> series;
  final Paper paper;

  @override
  late final List<Piece> pieces = () {
    final colours = paper.colours;
    final (:all, :bar) = drawn;
    String colourOf(MeasuredLine one) => series[one.line.series].colour;
    // One can read them where the pointer would be too.
    WordsPiece words(Box box, double down, String words, {Color? colour, bool isStrong = false}) =>
        WordsPiece(box.x + box.wide / 2, box.y + down, words, lettersIn(colour ?? colours.text, isStrong: isStrong), anchor: 'middle');
    return [
      // The longest one last, so that it lies on the others. On a light image and on a dark one, a line needs an edge.
      for (final one in all.reversed) ...[
        PathPiece(one.path, stroke: colours.card, thick: Shapes.lineRim, hasRoundEnds: true),
        PathPiece(one.path, stroke: paper.show(inkOf(colourOf(one))), thick: Shapes.lineChosen, hasRoundEnds: true),
      ],
      for (final one in all)
        if (one.tag case (:final box, words: final tag)) ...[
          BoxPiece(box, round: Shapes.roundTag, fill: paper.show(inkOf(colourOf(one)))),
          words(box, box.high / 2 + 4.5, tag, colour: paper.show(paper.inkOn(colourOf(one))), isStrong: true),
        ],
      if (bar case (:final box, words: final long, :final from, :final to, :final y)) ...[
        BoxPiece(box, round: Shapes.roundTrack, fill: colours.card.withValues(alpha: 0.86)),
        words(box, 16, long),
        PathPiece('M$from,${y}H$to', stroke: colours.text, thick: Shapes.lineWirePicked),
      ],
    ];
  }();

  @override
  String? keyAt(Offset at) {
    for (final (i, one) in drawn.all.indexed.toList().reversed) {
      if (one.tag case final tag? when rectOf(tag.box).contains(at)) return keyOf(0, i);
    }
    for (final (i, one) in drawn.all.indexed) {
      if (_isOn(one.path, at)) return keyOf(0, i);
    }
    return null;
  }

  /// As near as the edge around the line is wide.
  static bool _isOn(String path, Offset at) {
    final numbers = [for (final one in RegExp(r'-?[\d.]+').allMatches(path)) double.parse(one[0]!)];
    for (var i = 0; i + 3 < numbers.length; i += 4) {
      final from = Offset(numbers[i], numbers[i + 1]), along = Offset(numbers[i + 2], numbers[i + 3]) - from, way = at - from;
      final share = along.distanceSquared == 0 ? 0.0 : ((way.dx * along.dx + way.dy * along.dy) / along.distanceSquared).clamp(0.0, 1.0);
      if ((way - along * share).distance <= Shapes.lineRim / 2) return true;
    }
    return false;
  }

  @override
  Rect? placeOf(String key) {
    final at = int.parse(key.split('-').last);
    if (at >= drawn.all.length) return null;
    final numbers = [for (final one in RegExp(r'-?[\d.]+').allMatches(drawn.all[at].path)) double.parse(one[0]!)];
    return Rect.fromPoints(Offset(numbers[0], numbers[1]), Offset(numbers[2], numbers[3])).inflate(Shapes.lineRim / 2);
  }

  @override
  bool shouldRepaint(_LinesPainter old) => !identical(old.paper, paper) || old.drawn != drawn;
}

/// An image of the project, or why there is none.
class Loaded extends StatefulWidget {
  const Loaded({super.key, required this.of, required this.image, required this.ask, this.onSize});
  final String of;
  final Photo image;
  final AskImage ask;

  /// How many pixels it has, as soon as somebody knows.
  final void Function(Size size)? onSize;

  @override
  State<Loaded> createState() => _LoadedState();
}

class _LoadedState extends State<Loaded> {
  /// More pixels than this in one direction are not kept, because no card shows them.
  static const _most = 2048;
  Signal _signal = Signal();
  ui.Image? _image;
  String? _problem;

  (String, String?, Object) _whatOf(Loaded own) => (own.of, own.image.file, own.ask.what);

  void _keep(ui.Image? image, String? problem) => setState(() {
    _image?.dispose();
    _image = image;
    _problem = problem;
  });

  Future<void> _load() async {
    _signal.abort();
    final signal = _signal = Signal();
    final Uint8List bytes;
    try {
      bytes = await widget.ask.load(widget.of, widget.image.file, signal);
    } on Object catch (error) {
      if (!signal.isOver) _keep(null, wordsOf(error));
      return;
    }
    if (signal.isOver) return;
    try {
      final read = await ui.ImageDescriptor.encoded(await ui.ImmutableBuffer.fromUint8List(bytes));
      final size = Size(read.width.toDouble(), read.height.toDouble()), isWide = read.width >= read.height, isLarge = max(read.width, read.height) > _most;
      final codec = await read.instantiateCodec(targetWidth: isLarge && isWide ? _most : null, targetHeight: isLarge && !isWide ? _most : null);
      final image = (await codec.getNextFrame()).image;
      codec.dispose();
      read.dispose();
      if (signal.isOver) return image.dispose();
      _keep(image, null);
      widget.onSize?.call(size);
    } on Object {
      if (!signal.isOver) _keep(null, 'This is no image that can be shown');
    }
  }

  @override
  void initState() {
    super.initState();
    _load();
  }

  @override
  void didUpdateWidget(Loaded old) {
    super.didUpdateWidget(old);
    if (_whatOf(old) != _whatOf(widget)) _load();
  }

  @override
  void dispose() {
    _signal.abort();
    _image?.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final look = Look.of(context), image = _image, problem = _problem;
    return ClipRRect(
      borderRadius: BorderRadius.circular(Shapes.roundWell),
      child: ColoredBox(
        color: look.colours.track,
        child: image != null
            ? Semantics(image: true, label: widget.image.name, child: RawImage(image: image, fit: BoxFit.contain, filterQuality: FilterQuality.medium))
            : Padding(
                padding: const EdgeInsets.all(Gaps.s),
                child: Text(problem ?? '', overflow: TextOverflow.clip, style: look.words(size: Fonts.small, line: Fonts.line, colour: look.colours.soft)),
              ),
      ),
    );
  }
}
