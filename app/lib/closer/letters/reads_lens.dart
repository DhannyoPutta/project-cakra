// What a machine read, before it was laid on anything (FASTQ): how sure it was along the reads, and
// the reads themselves, one in each row.

import 'dart:async';
import 'dart:math';

import 'package:flutter/widgets.dart';

import '../../core/door.dart';
import '../../look/mixing.dart';
import '../../look/theme.dart';
import '../../look/wear.dart';
import '../../parts/button.dart';
import '../../parts/chart/words.dart' show percentWords;
import '../../parts/choice.dart';
import '../../parts/scrolled.dart';
import '../../state.dart' show inGroups, large, listOf, sentence;
import '../around.dart';
import '../lens.dart';
import '../span.dart';
import 'along.dart';
import 'genome_view.dart' show paintRuler;
import 'ink.dart';
import 'searching.dart';
import 'told.dart';

extension type RawRead(Json json) {
  int get number => json['number'];
  String get name => json['name'];
  int get long => json['long'];

  /// Only those that were asked for, and a sign for each that says how sure the machine was.
  String get letters => json['letters'];
  String get signs => json['signs'];

  /// How likely one of its letters is wrong.
  double? get doubt => (json['doubt'] as num?)?.toDouble();
  double? get strong => (json['strong'] as num?)?.toDouble();
  int get unknown => json['unknown'];
}

/// Of all letters at a place, or at several together: how sure the machine was, from the lowest
/// tenth to the highest, and how much of each letter there is.
extension type Spot(Json json) {
  double get low => (json['low'] as num).toDouble();
  double get from => (json['from'] as num).toDouble();
  double get middle => (json['middle'] as num).toDouble();
  double get to => (json['to'] as num).toDouble();
  double get high => (json['high'] as num).toDouble();
  List<num> get letters => (json['letters'] as List).cast();
}

class ReadsLens extends Lens with Searching {
  ReadsLens(this.thing, this.sum) : many = sum['many'], columns = listOf(sum['columns'], Spot.new) {
    final longest = max(1, sum['longest'] as int).toDouble();
    span = Span(longest, least: min(10, longest));
    rows = Span(max(1, shown).toDouble());
    span.addListener(_want);
    down.addListener(_onDown);
    rows.addListener(_onRows);
  }

  final OneThing thing;
  final Json sum;
  final int many;
  final List<Spot> columns;

  /// Which letters of the reads show, and which reads.
  late final Span span;
  late Span rows;
  final down = Down();

  /// In the order of the file, or those first of which the machine was the least sure.
  bool _isUnsure = false;
  bool get isUnsure => _isUnsure;
  int get shown => _isUnsure ? sum['unsure'] : many;
  set isUnsure(bool value) {
    if (value == _isUnsure) return;
    _isUnsure = value;
    _newest.drop();
    _reads = const [];
    rows.removeListener(_onRows);
    rows.dispose();
    rows = Span(max(1, shown).toDouble())..addListener(_onRows);
    down.value = 0;
    sees(_room);
  }

  // What shows.

  static const names = 150.0, _mostReads = 200;
  Size _room = Size.zero;
  double get wide => max(1, _room.width - names);
  double get cell => wide / span.long;

  /// The charts go where there is no room for them.
  double get head => (_room.height >= 420 ? 212 : 0) + 44;
  double get high => max(0, _room.height - head - 24);
  static const step = rowOfLetters;
  int _first = 0;
  List<RawRead> _reads = const [];
  ({int left, int wide}) _part = (left: 0, wide: 0);
  String? trouble;
  final _newest = Newest();

  void sees(Size room) {
    final isNew = _room == Size.zero;
    _room = room;
    // It begins with as many letters as can be read.
    if (isNew && cell < leastCell) span.show(0, wide / (leastCell + 1));
    down.most = max(0, shown * step - high);
    _onDown();
    tell();
  }

  void _onDown() {
    final first = down.value / step;
    _isGoing = true;
    rows.show(first, first + high / step);
    _isGoing = false;
    _want();
  }

  bool _isGoing = false;
  void _onRows() {
    if (!_isGoing) down.value = (rows.from * step).clamp(0, down.most);
  }

  /// The read in a row, if it is here.
  RawRead? readIn(int row) => row >= _first && row < _first + _reads.length ? _reads[row - _first] : null;
  int get left => _part.left;

  bool get _fits {
    final first = (down.value / step).floor(), last = min(shown, first + (high / step).ceil() + 1);
    return _part.left <= span.from && _part.left + _part.wide >= span.to.ceil() && _first <= first && _first + _reads.length >= last;
  }

  void _want() {
    if (_room.height == 0 || shown == 0 || _fits) return;
    unawaited(_newest.ask((signal) async {
      if (_fits) return;
      final most = ((high / step).ceil() * 2).clamp(1, _mostReads), from = max(0, (down.value / step).floor() - most ~/ 4);
      final start = max(0, (span.from - span.long / 2).floor()), long = min(20000, (2 * span.long).ceil() + 2), isUnsure = _isUnsure;
      try {
        final said = await thing.ask({'is': 'reads', 'from': from, 'most': most, 'left': start, 'wide': long, 'is_unsure': isUnsure}, signal: signal);
        if (isGone || isUnsure != _isUnsure) return;
        _reads = listOf(said['reads'], RawRead.new);
        _first = from;
        _part = (left: start, wide: long);
        trouble = null;
      } on Object catch (error) {
        if (signal.isOver || isGone) return;
        trouble = wordsOf(error);
      }
      tell();
    }));
  }

  // What is picked.

  ({int row, RawRead read, int? at})? picks;
  void pick(int row, int? at) {
    final read = readIn(row);
    if (read == null) return;
    picks = (row: row, read: read, at: at != null && at < read.long ? at : null);
    tell();
  }

  bool get isPickedSeen => picks != null && readIn(picks!.row)?.number == picks!.read.number && picks!.row * step >= down.value - step
      && picks!.row * step < down.value + high;

  /// Shows a read by its place in the file.
  Future<void> goTo(int number, {int? at}) async {
    isUnsure = false;
    down.value = (number * step - high / 2 + step / 2).clamp(0, down.most);
    if (at != null) span.bring(at.toDouble());
    final said = await thing.ask({'is': 'reads', 'from': number, 'most': 1, 'left': left, 'wide': max(1, _part.wide), 'is_unsure': false});
    final read = listOf(said['reads'], RawRead.new).firstOrNull;
    if (isGone || read == null) return;
    picks = (row: number, read: read, at: at);
    tell();
  }

  @override
  Future<String?> searchFor(String typed, {required bool isBack}) async {
    if (RegExp(r'^[\d,\s]+$').hasMatch(typed)) {
      final number = int.tryParse(typed.replaceAll(RegExp(r'[,\s]'), '')) ?? 0;
      if (number < 1 || number > many) return 'There is no such read';
      await goTo(number - 1);
      return '';
    }
    final here = _isUnsure ? null : picks?.read.number, from = here == null ? (isBack ? many : 0) : isBack ? here : here + 1;
    final got = await thing.ask({'is': 'find', 'words': typed, 'from': from, 'back': isBack});
    if (got['asks'] != null) return Searching.tooMuch;
    final hit = got['hit'] as Json?;
    if (hit == null) return here == null ? null : isBack ? 'Not before this' : 'Not after this';
    await goTo(hit['number'], at: hit['from']);
    return hit['is_across'] == true ? 'Found on the opposite strand' : 'Enter goes to the next one';
  }

  @override
  String get words {
    final each = '${sum['shortest'] == sum['longest'] ? '' : 'up to '}${inGroups(sum['longest'])} letters each';
    return '${inGroups(many)} ${many == 1 ? 'read' : 'reads'}, $each, ${sizeWords(thing.about.bytes)}';
  }

  @override
  String? get name => thing.thing.name;

  @override
  List<Widget> tools(BuildContext context) => [
    ...searchTools(context, words: 'Find a read by its number, its name or its letters', hint: 'Number, name, letters'),
    OneOf<bool>(words: 'The order of the reads', isLow: true, value: isUnsure, onPick: (value) => isUnsure = value,
        all: const [(false, 'As in the file'), (true, 'Least sure first')]),
    zoomTools(span),
  ];

  @override
  Widget stage(BuildContext context) => ReadsView(this);
  @override
  Widget groups(BuildContext context) => _ReadsGroups(this);
  @override
  Widget overview(BuildContext context) => _ReadsOverview(this);
  @override
  Widget picked(BuildContext context) => _ReadPicked(this);

  @override
  bool onKey(KeyEvent event) => Searching.onZoomKey(event, span);

  @override
  void dispose() {
    _newest.dispose();
    span.dispose();
    rows.dispose();
    down.dispose();
    super.dispose();
  }
}

/// `1 in 1,000 letters wrong`, for a number of FASTQ.
String _wrongIn(num sure) => doubtWords(pow(10, -sure / 10).toDouble());

class ReadsView extends StatefulWidget {
  const ReadsView(this.lens, {super.key});
  final ReadsLens lens;

  @override
  State<ReadsView> createState() => _ReadsViewState();
}

class _ReadsViewState extends State<ReadsView> {
  final _printer = Printer();
  Ink? _ink;

  @override
  void dispose() {
    _printer.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final look = Look.of(context), lens = widget.lens;
    if (_ink?.look != look) {
      _ink = Ink(look, isProtein: false);
      _printer.dispose();
    }
    if (lens.many == 0) return const Padding(padding: EdgeInsets.all(Gaps.l), child: Note('There is no read in this file.'));
    final columns = lens.columns;
    return Along(
      span: lens.span, down: lens.down, left: ReadsLens.names, isScrolled: true, about: 'The reads, and how sure the machine was of them',
      said: [
        'Reads ${inGroups(lens.rows.from.floor() + 1)} to ${inGroups(lens.rows.to.round())} of ${inGroups(lens.shown)}',
        if (columns.isNotEmpty) 'Of the first letters ${_wrongIn(columns.first.middle)} is wrong, and of the last ones ${_wrongIn(columns.last.middle)}',
      ].join('. '),
      onRoom: lens.sees,
      onPick: (at) {
        if (at.dy < lens.head) return;
        lens.pick((at.dy - lens.head + lens.down.value) ~/ ReadsLens.step,
            at.dx < ReadsLens.names ? null : lens.span.placeOf(at.dx - ReadsLens.names, lens.wide).floor());
      },
      painter: ReadsPainter(lens, _ink!, _printer, Glyphs.of(MediaQuery.devicePixelRatioOf(context))),
    );
  }
}

class ReadsPainter extends CustomPainter {
  ReadsPainter(this.lens, this.ink, this.printer, this.glyphs) : super(repaint: Listenable.merge([lens, lens.span, lens.down]));
  final ReadsLens lens;
  final Ink ink;
  final Printer printer;
  final Glyphs glyphs;
  Look get look => ink.look;
  static const _left = ReadsLens.names;

  void _words(Canvas canvas, String words, double x, double y, {Color? colour, bool isRight = false, bool isStrong = false, double most = double.infinity}) {
    final one = printer.of(look, words, colour: colour, most: most, isStrong: isStrong);
    one.paint(canvas, Offset(isRight ? x - one.width : x, y));
  }

  @override
  void paint(Canvas canvas, Size size) {
    canvas.clipRect(Offset.zero & size);
    final head = lens.head;
    if (head > 200) {
      final wide = (size.width - 2 * Gaps.m - 2 * Gaps.xl) / 3;
      for (final (i, chart) in [_sure, _shares, _longs].indexed) {
        chart(canvas, Rect.fromLTWH(Gaps.m + i * (wide + Gaps.xl), 0, wide, head - 38));
      }
    }
    _reads(canvas, size);
  }

  /// A title, lines with their words on the left, and the place for the picture.
  Rect _chart(Canvas canvas, Rect box, String title, List<(double, String)> lines, String first, String last, [String below = '']) {
    final colours = look.colours, left = lines.fold(0.0, (most, one) => max(most, printer.of(look, one.$2).width)) + Gaps.s;
    _words(canvas, title, box.left, Gaps.s, colour: colours.text, isStrong: true, most: box.width);
    final inner = Rect.fromLTRB(box.left + left, 36, box.right - 14, box.bottom - 30), line = Paint()..color = colours.gridStrong;
    for (final (at, words) in lines) {
      final y = inner.bottom - at * inner.height;
      canvas.drawRect(Rect.fromLTWH(inner.left, y.floorToDouble(), inner.width, 1), line);
      _words(canvas, words, inner.left - Gaps.s, y - 8, isRight: true);
    }
    _words(canvas, first, inner.left, inner.bottom + 3);
    _words(canvas, last, inner.right, inner.bottom + 3, isRight: true);
    if (below.isNotEmpty) _words(canvas, below, inner.left, inner.bottom + 18, most: box.right - inner.left);
    return inner;
  }

  static String _nth(int number) => 'letter ${inGroups(number)}';

  void _sure(Canvas canvas, Rect box) {
    final all = lens.columns, colours = look.colours, most = max(40.0, all.fold(0.0, (most, one) => max(most, one.high)));
    final inner = _chart(canvas, box, 'How sure the machine was', [for (final sure in const [10, 20, 30, 40]) (sure / most, '$sure')], _nth(1),
        _nth(lens.sum['longest']),
      '20: 1 in 100 is wrong. 30: 1 in 1,000.');
    if (all.isEmpty) return;
    double x(int i) => inner.left + (i + 0.5) / all.length * inner.width;
    double y(double sure) => inner.bottom - sure / most * inner.height;
    Path band(double Function(Spot one) low, double Function(Spot one) high) => Path()
      ..addPolygon([for (final (i, one) in all.indexed) Offset(x(i), y(high(one))), for (var i = all.length - 1; i >= 0; i--) Offset(x(i), y(low(all[i])))],
          true);
    canvas
      ..drawPath(band((one) => one.low, (one) => one.high), Paint()..color = mix(colours.panel, colours.seriesBlue, 0.18))
      ..drawPath(band((one) => one.from, (one) => one.to), Paint()..color = mix(colours.panel, colours.seriesBlue, 0.42));
    _line(canvas, [for (final (i, one) in all.indexed) Offset(x(i), y(one.middle))], colours.seriesBlue);
  }

  void _line(Canvas canvas, List<Offset> points, Color colour) => canvas.drawPath(Path()..addPolygon(points, false), Paint()
    ..color = colour
    ..style = PaintingStyle.stroke
    ..strokeWidth = Shapes.linePicture);

  void _shares(Canvas canvas, Rect box) {
    final all = lens.columns, sum = lens.sum;
    final highest = all.fold(0.0, (most, one) => one.letters.fold(most, (most, share) => max(most, share.toDouble()))),
        top = ((highest * 10).ceil() / 10).clamp(0.4, 1.0);
    final inner = _chart(canvas, box, 'Share of each letter',
        [for (var share = 0.0; share <= top + 0.01; share += top > 0.6 ? 0.25 : 0.1) (share / top, '${(share * 100).round()}%')],
      _nth(1), _nth(sum['longest']), 'In all: ${percentWords((sum['strong'] as num? ?? 0) * 100)} G and C');
    if (all.isEmpty) return;
    final ends = <(double, String, Color)>[];
    for (final (letter, name) in const ['A', 'C', 'G', 'T', 'N'].indexed) {
      if (letter == 4 && all.every((one) => one.letters[4] < 0.005)) continue;
      final colour = letter == 4 ? look.colours.soft : colourOf(name.codeUnitAt(0), look.colours, isProtein: false);
      double y(Spot one) => inner.bottom - one.letters[letter] / top * inner.height;
      _line(canvas, [for (final (i, one) in all.indexed) Offset(inner.left + (i + 0.5) / all.length * inner.width, y(one))], colour);
      ends.add((y(all.last), name, colour));
    }
    // The name at the end of each line, moved apart where they would lie on each other.
    ends.sort((a, b) => a.$1.compareTo(b.$1));
    final places = [for (final (at, _, _) in ends) at];
    for (var i = 1; i < places.length; i++) {
      places[i] = max(places[i], places[i - 1] + 13);
    }
    for (var i = places.length - 1, most = inner.bottom; i >= 0; i--, most -= 13) {
      places[i] = min(places[i], most);
    }
    for (final (i, (_, name, colour)) in ends.indexed) {
      final last = places[i];
      canvas.drawRect(Rect.fromLTWH(inner.right + 2, last - 1, 3, 2), Paint()..color = colour);
      _words(canvas, name, inner.right + 6, last - 8, colour: look.colours.text, isStrong: true);
    }
  }

  void _longs(Canvas canvas, Rect box) {
    final said = lens.sum['longs'] as Json, each = said['each'] as int, many = (said['many'] as List).cast<int>(),
        first = max(0, many.indexWhere((one) => one > 0));
    final some = many.sublist(first), most = some.fold(1, max), isOne = lens.sum['shortest'] == lens.sum['longest'];
    final inner = _chart(canvas, box, 'How long the reads are', [(0, '0'), (1, roughly(most))], inGroups(lens.sum['shortest']),
        '${inGroups(lens.sum['longest'])} letters',
      isOne ? 'All have the same length' : 'Together ${roughly(lens.sum['all'])} letters');
    final wide = min(40.0, inner.width / some.length), paint = Paint()..color = look.colours.seriesBlue;
    for (final (i, one) in some.indexed) {
      if (one == 0) continue;
      final high = max(1.0, one / most * inner.height), left = isOne ? inner.right - wide : inner.left + i * inner.width / some.length;
      canvas.drawRect(Rect.fromLTWH(left, inner.bottom - high, max(1, (isOne ? wide : inner.width / some.length) - (wide >= 4 ? 1 : 0)), high), paint);
    }
    assert(each > 0, 'a width of each bar');
  }

  void _reads(Canvas canvas, Size size) {
    final colours = look.colours, span = lens.span, wide = size.width - _left, bottom = size.height - 22, top = lens.head, cell = wide / span.long,
        step = ReadsLens.step;
    if (wide < 2) return;
    _words(canvas, lens.isUnsure ? 'The ${inGroups(lens.shown)} least sure' : 'The reads', Gaps.s, top - 20, colour: colours.text, isStrong: true,
        most: _left - Gaps.m);
    canvas
      ..save()
      ..translate(0, top - 24)
      ..clipRect(Rect.fromLTWH(0, 0, size.width, 24));
    paintRuler(canvas, size, span, look, printer, bottom: 24, left: _left);
    canvas
      ..restore()
      ..save()
      ..clipRect(Rect.fromLTRB(0, top, size.width, bottom));
    final cells = Cells(canvas), letters = Letters(canvas, glyphs), ratio = glyphs.ratio, isNear = cell >= leastCell, gap = cell >= 6 ? 1 : 0;
    double x(int place) => _left + ((place - span.from) * cell * ratio).roundToDouble() / ratio;
    final first = (lens.down.value / step).floor(), last = min(lens.shown, first + ((bottom - top) / step).ceil() + 1);
    final start = max(lens.left, span.from.floor()), names = <(String, double, Color?)>[];
    for (var row = first; row < last; row++) {
      final read = lens.readIn(row), y = ((top + row * step - lens.down.value) * ratio).roundToDouble() / ratio;
      if (read == null) continue;
      names.add(('read ${inGroups(read.number + 1)}', y, lens.picks?.read.number == read.number ? colours.text : null));
      final all = read.letters, signs = read.signs, end = min(lens.left + all.length, span.to.ceil());
      for (var place = start; place < end; place++) {
        final letter = all.codeUnitAt(place - lens.left), sure = Ink.stepOf(signs.codeUnitAt(place - lens.left) - 33), left = x(place);
        cells.add(left, y, max(x(place + 1) - gap, left + 1), y + step - 1, ink.cellOf(letter, sure));
        if (isNear) letters.add(letter, (left + x(place + 1) - gap) / 2, y + (step - 1) / 2, ink.onCell(letter, sure));
      }
    }
    canvas
      ..save()
      ..clipRect(Rect.fromLTRB(_left, top, size.width, bottom));
    cells.paint();
    letters.paint();
    canvas.restore();
    for (final (words, y, colour) in names) {
      _words(canvas, words, Gaps.s, y, colour: colour, most: _left - Gaps.m);
    }
    if (lens.isPickedSeen) {
      final y = top + lens.picks!.row * step - lens.down.value;
      canvas.drawRect(Rect.fromLTRB(1, y - 1, size.width - 1, y + step), Paint()
        ..color = colours.main
        ..style = PaintingStyle.stroke
        ..strokeWidth = Shapes.lineChosen);
    }
    canvas.restore();
    final charts = lens.head > 200 ? ' The charts count all reads of the file.' : '';
    final said = lens.trouble ?? 'The paler a letter, the less sure the machine was.$charts';
    _words(canvas, said, Gaps.s, bottom + 2, most: size.width - 2 * Gaps.s);
  }

  @override
  bool shouldRepaint(ReadsPainter old) => old.lens != lens || old.ink != ink || old.glyphs != glyphs;
}

class _ReadsGroups extends StatelessWidget {
  const _ReadsGroups(this.lens);
  final ReadsLens lens;

  @override
  Widget build(BuildContext context) {
    final sum = lens.sum, look = Look.of(context), colours = look.colours, soft = look.words(size: Fonts.small, line: Fonts.lineSmall);
    return sideOf(about: 'What is in it', [
      for (final one in sum['trouble'] as List) Note(sentence(large('$one'))),
      const SideTitle('All reads'),
      Facts([
        Facts.one('reads', inGroups(lens.many)), Facts.one('letters', inGroups(sum['all'])),
        Facts.one('length', sum['shortest'] == sum['longest'] ? inGroups(sum['longest']) : '${inGroups(sum['shortest'])} to ${inGroups(sum['longest'])}'),
        Facts.one('likely wrong', '${doubtWords((sum['doubt'] as num).toDouble())} letters'),
        Facts.one('sure, 30 or more (Q30)', percentWords((sum['sure30'] as num) * 100)),
        Facts.one('G and C', percentWords((sum['strong'] as num? ?? 0) * 100)),
        Facts.one('not known (N)', inGroups(sum['unknown'])),
      ]),
      if (sum['zero'] == 64) const Note('Its signs count from 64, as old machines wrote them.'),
      const SideTitle('How sure the machine was'),
      for (final (step, words) in const ['not sure, under 10', 'less sure, 10 to 19', 'quite sure, 20 to 29', 'sure, 30 and more'].indexed) Padding(
        padding: const EdgeInsets.symmetric(vertical: 2),
        child: Row(spacing: Gaps.s, children: [
          Row(mainAxisSize: MainAxisSize.min, children: [for (final letter in const ['A', 'C', 'G', 'T']) Container(
            width: 14, height: 16, margin: const EdgeInsets.only(right: 1), alignment: Alignment.center,
            color: Color(_ink(look).cellOf(letter.codeUnitAt(0), step)),
            child: Text(letter, style: look.words(size: Fonts.small, line: 16, isCode: true, colour: Color(_ink(look).onCell(letter.codeUnitAt(0), step)))),
          )]),
          Expanded(child: Text(words, maxLines: 1, overflow: TextOverflow.ellipsis, style: soft.copyWith(color: colours.soft))),
        ]),
      ),
    ]);
  }

  static Ink _ink(Look look) => _inks[look] ??= Ink(look, isProtein: false);
  static final _inks = Expando<Ink>();
}

class _ReadsOverview extends StatelessWidget {
  const _ReadsOverview(this.lens);
  final ReadsLens lens;

  String get _seen => 'You see reads ${inGroups(lens.rows.from.floor() + 1)} to ${inGroups(lens.rows.to.round())} of ${inGroups(lens.shown)}';

  @override
  Widget build(BuildContext context) {
    final look = Look.of(context), soft = look.words(size: Fonts.small, line: Fonts.lineSmall, colour: look.colours.soft),
        along = (lens.sum['along'] as List).cast<num?>();
    final most = along.fold(0.0, (most, one) => max(most, (one ?? 0).toDouble()));
    return Padding(
      padding: const EdgeInsets.fromLTRB(Gaps.m, Gaps.s, Gaps.m, Gaps.s),
      child: Column(crossAxisAlignment: CrossAxisAlignment.stretch, spacing: Gaps.xs, children: [
        Row(children: [
          Expanded(child: ListenableBuilder(listenable: lens.rows, builder: (_, _) => Text(_seen, maxLines: 1, overflow: TextOverflow.ellipsis, style: soft))),
          Text(lens.isUnsure ? 'the least sure on the left' : 'how many letters are likely wrong, up to ${doubtWords(most)}', style: soft),
        ]),
        Expanded(child: Ribbon(span: lens.rows, about: 'All reads, in the order of the file', said: (_) => _seen, repaint: lens, paint: (canvas, size, look) {
          if (lens.isUnsure || along.isEmpty || most == 0) return canvas.drawRect(Offset.zero & size, Paint()..color = look.colours.track);
          final grey = Paint()..color = look.colours.seriesGrey, each = size.width / along.length;
          for (final (i, one) in along.indexed) {
            if (one != null) canvas.drawRect(Rect.fromLTRB(i * each, size.height * (1 - 0.92 * one / most), (i + 1) * each, size.height), grey);
          }
        })),
      ]),
    );
  }
}

class _ReadPicked extends StatelessWidget {
  const _ReadPicked(this.lens);
  final ReadsLens lens;

  @override
  Widget build(BuildContext context) {
    final picked = lens.picks, look = Look.of(context);
    if (picked == null) return sideOf(about: 'Picked', const [Note('Click a read to see all about it.')]);
    final (row: _, :read, :at) = picked;
    final place = at == null ? -1 : at - lens.left, has = lens.isPickedSeen ? lens.readIn(picked.row) ?? read : read;
    final isHere = place >= 0 && place < has.letters.length, sure = isHere ? has.signs.codeUnitAt(place) - 33 : 0, some = has.letters;
    return sideOf(about: 'Picked: read ${read.number + 1}', [
      Padding(padding: const EdgeInsets.only(bottom: Gaps.s),
          child: Text('Read ${inGroups(read.number + 1)}', style: look.words(size: Fonts.calm, line: Fonts.line, weight: Fonts.strong))),
      if (!lens.isPickedSeen) Padding(padding: const EdgeInsets.only(bottom: Gaps.s),
          child: Wrap(spacing: Gaps.s, crossAxisAlignment: WrapCrossAlignment.center, children: [
        Text('It does not show now.', style: look.words(size: Fonts.calm, line: Fonts.line, colour: look.colours.soft)),
        Button('Go there', isLow: true, onPress: () => unawaited(lens.goTo(read.number, at: at))),
      ])),
      Facts([
        Facts.one('name', read.name), Facts.one('length', '${inGroups(read.long)} letters'),
        if (read.doubt case final doubt?) Facts.one('likely wrong', '${doubtWords(doubt)} letters', doubt > 0.05 ? 'heavy' : null),
        if (read.strong case final strong?) Facts.one('G and C', percentWords(strong * 100)),
        if (read.unknown > 0) Facts.one('not known (N)', inGroups(read.unknown)),
      ]),
      if (isHere) ...[
        SideTitle('Letter ${inGroups(at! + 1)}'),
        Facts([Facts.one('letter', has.letters[place]), Facts.one('how sure the machine was', '$sure, wrong in ${_wrongIn(sure)}')]),
      ],
      SideTitle(some.length < read.long ? 'A part of its letters' : 'Its letters'),
      Text(some.length > 600 ? '${some.substring(0, 600)}…' : some, style: look.words(size: Fonts.small, line: Fonts.line, isCode: true)),
    ]);
  }
}
