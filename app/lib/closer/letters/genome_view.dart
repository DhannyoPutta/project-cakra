// How a sequence and what lies on it is painted: the letters, how often each place was read, genes
// and variants, and the reads themselves, one below the other on the same line.

import 'dart:math';
import 'dart:typed_data';

import 'package:flutter/widgets.dart';

import '../../look/mixing.dart';
import '../../look/theme.dart';
import '../../look/wear.dart';
import '../../parts/scrolled.dart' show Note;
import '../../state.dart' show inGroups;
import '../span.dart';
import 'along.dart';
import 'genome_lens.dart';
import 'ink.dart';
import 'layer.dart';
import 'told.dart';

class GenomeView extends StatefulWidget {
  const GenomeView(this.lens, {super.key});
  final GenomeLens lens;

  @override
  State<GenomeView> createState() => _GenomeViewState();
}

class _GenomeViewState extends State<GenomeView> {
  final _printer = Printer();
  Ink? _ink;
  Sheet _sheet = Sheet();

  GenomeLens get _lens => widget.lens;

  @override
  void dispose() {
    _printer.dispose();
    super.dispose();
  }

  void _onPick(Offset at) {
    final place = _lens.span.placeOf(at.dx, _lens.wide).floor();
    if (_lens.sequence == null || place < 0 || place >= _lens.span.all) return;
    for (final (box, mark, layer) in _sheet.marks) {
      if (box.contains(at)) return _lens.pick(max(mark.from, min(place, max(mark.from, mark.to - 1))), mark: mark, from: layer);
    }
    final read = _sheet.readAt(at, place);
    _lens.pick(place, read: read?.at, readTo: read?.to);
  }

  String get _said {
    final GenomeLens(:span, :picks) = _lens;
    return [
      'You see ${inGroups(span.from.floor() + 1)} to ${inGroups(span.to.ceil())} of ${inGroups(span.all.round())}',
      if (picks != null) 'Picked: ${placeWords(picks.name, picks.at)}${_lens.isPickedSeen ? '' : ', which does not show now'}',
    ].join('. ');
  }

  @override
  Widget build(BuildContext context) {
    final look = Look.of(context), lens = _lens;
    if (lens.sequence == null) return const Padding(padding: EdgeInsets.all(Gaps.l), child: Note('There is no sequence in this file.'));
    final isProtein = lens.letters?.isProtein ?? false;
    if (_ink?.look != look || _ink?.isProtein != isProtein) {
      _ink = Ink(look, isProtein: isProtein);
      _printer.dispose();
    }
    return Along(
      span: lens.span, down: lens.down, about: 'The sequence ${lens.sequence!.name}', said: _said, onRoom: (room) => lens.sees(room.width), onPick: _onPick,
      painter: GenomePainter(lens, _ink!, _printer, Glyphs.of(MediaQuery.devicePixelRatioOf(context)), onSheet: (sheet) => _sheet = sheet),
    );
  }
}

/// Where things were painted, for whoever clicks on them.
class Sheet {
  final marks = <(Rect, Mark, Layer)>[];
  Rect reads = Rect.zero;
  double step = 1, down = 0;
  List<Read> _all = const [];

  Read? readAt(Offset at, int place) {
    if (!reads.contains(at)) return null;
    final row = (at.dy - reads.top + down) ~/ step;
    return _all.where((one) => one.row == row && one.from <= place && one.to > place).firstOrNull;
  }
}

/// Above each track is a line with what it is.
const _head = 20.0, _ruler = 22.0, _foot = 22.0;

class GenomePainter extends CustomPainter {
  GenomePainter(this.lens, this.ink, this.printer, this.glyphs, {required this.onSheet}) : span = lens.span,
      super(repaint: Listenable.merge([lens, lens.span, lens.down]));

  final GenomeLens lens;
  final Ink ink;
  final Printer printer;
  final Glyphs glyphs;
  final ValueChanged<Sheet> onSheet;
  final Span span;

  Look get look => ink.look;

  @override
  void paint(Canvas canvas, Size size) {
    final sheet = Sheet(), wide = size.width, bottom = size.height - _foot;
    canvas.clipRect(Offset.zero & size);
    if (wide < 2 || span.long <= 0) return;
    paintRuler(canvas, size, span, look, printer, bottom: bottom);
    final cells = Cells(canvas), letters = Letters(canvas, glyphs), cell = wide / span.long, isNear = cell >= leastCell;
    final on = lens.layers.where((one) => one.isOn && one.sequence != null).toList(), isAlone = on.length == 1;
    _paintPlace(canvas, size, bottom);
    var y = _ruler + Gaps.xs;
    Rect track(double high, String title, [String said = '']) {
      _words(canvas, title, Gaps.s, y);
      if (said.isNotEmpty) _words(canvas, said, wide - Gaps.s, y, isRight: true);
      final box = Rect.fromLTWH(0, y + _head, wide, max(0, high));
      y = box.bottom + Gaps.s;
      return box;
    }

    final reference = lens.letters, reads = lens.reads;
    if (reference?.now case final piece?) {
      if (piece.letters != null && cell >= 2) {
        final name = reference!.isProtein ? 'The protein' : 'The letters';
        _letters(cells, letters, track(rowOfLetters, isAlone || reads != null && isNear ? name : '$name of ${reference.thing.called}'), piece, cell);
        if (isNear && reads == null && !reference.isProtein) _across(canvas, cells, letters,
            track(rowOfLetters, 'The opposite strand, which reads from right to left'), piece, cell);
        if (isNear && reads == null && !reference.isProtein) _frames(cells, letters,
            track(3 * (rowOfLetters + 2), 'The protein it would make, if one begins to read at each of the three places'), piece, cell);
      }
      if ((isAlone || cell < 2) && !(reference!.isProtein && piece.share == null)) {
        final what = reference.isProtein ? 'Share of letters that avoid water' : 'Share of G and C', each = piece.each;
        final title = each != null ? '$what, lowest and highest of each ${inGroups(each)} letters' : piece.letters != null
            ? '$what in the ${_around * 2} letters around' : what;
        final box = track(isAlone ? min(260, bottom * 0.5) : 44, title, piece.hasUnknown ? 'grey: unknown letters (N)' : '');
        _withWhole(canvas, cells, box, reference, (piece) => paintShare(canvas, cells, box, piece, span.from, span.to, look, printer, hasScale: isAlone));
      }
    }
    if (reads?.now case final piece?) {
      final isFar = piece.reads == null, most = highestOf(reads!.covers(span) ? piece : reads.whole ?? piece, span.from, span.to), each = piece.each ?? 1;
      if (reads.sequence!.many == 0) {
        track(0, 'No read lies on ${reads.sequence!.name}');
      } else {
        final box = track(isFar && isAlone ? min(260, bottom * 0.55) : isFar ? min(160, bottom * 0.3) : 56,
            'How often each place was read${isFar ? ', from the lowest to the highest${each > 1 ? ' of ${inGroups(each)} together' : ''}' : ''}',
            'up to ${inGroups(most.round())}');
        _withWhole(canvas, cells, box, reads, (piece) => paintDepth(cells, box, piece, span.from, span.to, most, look));
        _much(canvas, box, reads, piece, most, cell);
      }
    }
    for (final layer in on.where((one) => one.isMarks)) {
      final piece = layer.now;
      if (piece == null) continue;
      final title = layer.isVariants ? 'Variants' : layer.kind == 'gff' ? 'Genes' : layer.thing.called;
      if (piece.marks == null) {
        final most = piece.most, failed = (layer.sum['failed'] as int) > 0;
        final box = track(isAlone ? min(260, bottom * 0.5) : 44, '$title, how many in each place',
            failed ? 'grey: did not pass all checks' : 'up to ${inGroups(most.round())}');
        paintCounts(cells, box, piece, span.from, span.to, most, look, isOrange: layer.isVariants);
      } else {
        _marks(canvas, sheet, layer, piece, track, room: isAlone ? bottom - y - _head : reads == null ? (bottom - y) / 2 : 78, title: title);
      }
    }
    if (reads?.now case final piece? when piece.reads != null) {
      final own = piece.reads!, high = bottom - y - _head, step = isNear ? rowOfLetters : (high / max(1, piece.rows)).clamp(6.0, 11.0);
      lens.down.most = max(0, piece.rows * step - high);
      sheet
        ..step = step
        ..down = min(lens.down.value, lens.down.most)
        .._all = own;
      final said = [
        if (piece.hidden > 0 && (piece.rows >= 400 || piece.isCutBefore(span.to))) '${inGroups(piece.hidden)} near here not shown',
        if (lens.down.most > 1) 'more below: drag, or ↑ and ↓',
      ].join(', ');
      final knows = own.any((one) => !one.isUnknown), isCompared = !knows && isNear && reference?.now?.letters != null;
      sheet.reads = track(high, piece.isPart ? 'Too many reads lie here to show them' : own.isEmpty ? 'No read lies here' : knows ? 'The reads' : isCompared ? 'The reads, compared with ${reference!.thing.called}'
          : 'The reads. The file does not say where they differ from the reference', said);
      _reads(canvas, cells, letters, sheet, own, piece, reference?.now, cell);
    } else {
      lens.down.most = 0;
    }
    cells.paint();
    letters.paint();
    _paintPicked(canvas, sheet, cell);
    _words(canvas, _legend(cell, isNear), Gaps.s, bottom + 2, most: wide - 2 * Gaps.s);
    onSheet(sheet);
  }

  /// Draws what is here. Beside it, where the closer part is still on its way, stands the whole from far away.
  void _withWhole(Canvas canvas, Cells cells, Rect box, Layer layer, void Function(Piece piece) draw) {
    final now = layer.now!, whole = layer.whole;
    cells.paint();
    void inside(double from, double to, Piece piece) {
      final part = Rect.fromLTRB(max(0, span.xOf(from, box.width)), box.top - 1, min(box.width, span.xOf(to, box.width)), box.bottom + 1);
      if (part.width <= 0) return;
      canvas
        ..save()
        ..clipRect(part);
      draw(piece);
      cells.paint();
      canvas.restore();
    }
    if (whole != null && !layer.covers(span)) {
      inside(span.from, now.from.toDouble(), whole);
      inside(now.to.toDouble(), span.to, whole);
    }
    inside(now.from.toDouble(), now.to.toDouble(), now);
  }

  String _legend(double cell, bool isNear) {
    final reads = lens.reads;
    if (reads?.now?.reads != null && span.long <= Layer.mostReads) {
      final pale = isNear ? 'Pale letter: the machine was not sure. Pale read: it may belong elsewhere. ' : 'Pale read: it may belong somewhere else. ';
      return 'Orange differs. ${pale}Only an outline: a copy, or it does not count.';
    }
    final each = cell >= 1 ? '' : 'Each line stands for ${roughly((1 / cell).round())} letters. ';
    return reads != null ? '${each}Single reads show from ${inGroups(Layer.mostReads)} letters on.' : each;
  }

  void _words(Canvas canvas, String words, double x, double y, {bool isRight = false, Color? colour, double most = double.infinity}) {
    if (words.isEmpty) return;
    final one = printer.of(look, words, colour: colour, most: most);
    one.paint(canvas, Offset(isRight ? x - one.width : x, y));
  }

  /// A light line through everything at the picked place.
  void _paintPlace(Canvas canvas, Size size, double bottom) {
    final picked = lens.picks;
    if (picked != null && lens.isPickedSeen) {
      final x = span.xOf(picked.at.toDouble(), size.width), wide = max(2.0, size.width / span.long);
      canvas.drawRect(Rect.fromLTRB(x, _ruler, x + wide, bottom), Paint()..color = look.colours.picked);
    }
    if (lens.marked case (:final name, :final from, :final to) when name == lens.sequence?.name && to > span.from && from < span.to) {
      final box = Rect.fromLTRB(span.xOf(from.toDouble(), size.width), _ruler,
          max(span.xOf(to.toDouble(), size.width), span.xOf(from.toDouble(), size.width) + 2), _ruler + 3);
      canvas.drawRect(box, Paint()..color = look.colours.main);
    }
  }

  (int, int) _seen(int from, int to) => (max(from, span.from.floor()), min(to, span.to.ceil()));

  /// Sharp edges, and a gap where there is room for one.
  double _x(int place, double cell) => ((place - span.from) * cell * glyphs.ratio).roundToDouble() / glyphs.ratio;

  void _letters(Cells cells, Letters letters, Rect box, Piece piece, double cell) {
    final (from, to) = _seen(piece.from, piece.to);
    final all = piece.letters!, gap = cell >= 6 ? 1 : 0;
    for (var place = from; place < to; place++) {
      final letter = all.codeUnitAt(place - piece.from), left = _x(place, cell), right = _x(place + 1, cell);
      cells.add(left, box.top, right - gap, box.bottom, ink.cellOf(letter));
      if (cell >= leastCell) letters.add(letter, (left + right - gap) / 2, box.center.dy, ink.onCell(letter));
    }
  }

  void _across(Canvas canvas, Cells cells, Letters letters, Rect box, Piece piece, double cell) {
    final (from, to) = _seen(piece.from, piece.to);
    for (var place = from; place < to; place++) {
      final letter = opposite(piece.letters!.codeUnitAt(place - piece.from)), left = _x(place, cell), right = _x(place + 1, cell);
      cells.add(left, box.top, right - 1, box.bottom, ink.same);
      letters.add(letter, (left + right - 1) / 2, box.center.dy, ink.onSame);
    }
  }

  /// Three letters of DNA mean one of a protein. The three rows begin one letter after the other.
  void _frames(Cells cells, Letters letters, Rect box, Piece piece, double cell) {
    final all = piece.letters!, colours = look.colours, start = colours.seriesBlue.toARGB32(), stop = colours.soft.toARGB32(), calm = colours.card.toARGB32();
    final onStart = ink.onCell(0x41), onStop = colours.panel.toARGB32();
    for (var place = max(piece.from, span.from.floor() - 2); place < min(piece.to - 2, span.to.ceil()); place++) {
      final row = place % 3, top = box.top + row * (rowOfLetters + 2), at = place - piece.from;
      final made = proteinOf(all.codeUnitAt(at), all.codeUnitAt(at + 1), all.codeUnitAt(at + 2)), left = _x(place, cell), right = _x(place + 3, cell);
      cells.add(left, top, right - 1, top + rowOfLetters, made == 'M' ? start : made == '*' ? stop : calm);
      letters.add(made.codeUnitAt(0), (left + right - 1) / 2, top + rowOfLetters / 2, made == 'M' ? onStart : made == '*' ? onStop : ink.onSame);
    }
  }

  /// Where many reads differ, as the share of those that do.
  void _much(Canvas canvas, Rect box, Layer reads, Piece piece, double most, double cell) {
    final orange = Paint()..color = look.colours.seriesOrange;
    if (piece.depth != null) {
      for (final (:at, :many) in piece.differs) {
        final differs = many.reduce(max), all = piece.depth![at - piece.from].round() + many[5];
        if (at < span.from.floor() || at >= span.to || !isMuch(differs, all)) continue;
        canvas.drawRect(Rect.fromLTWH(_x(at, cell), box.bottom - differs / max(1, most) * box.height, max(2, cell - (cell >= 6 ? 1 : 0)),
            differs / max(1, most) * box.height), orange);
      }
      return;
    }
    // From far away, where they are and where there are the most. Variants say the same.
    if (lens.layerOf('vcf') != null) return;
    final cells = Cells(canvas);
    paintTicks(cells, box, [for (final one in reads.differs ?? const <({int at, int many, int all})>[]) span.xOf(one.at.toDouble(), box.width)], look);
    cells.paint();
  }

  void _marks(Canvas canvas, Sheet sheet, Layer layer, Piece piece, Rect Function(double high, String title, [String said]) track,
      {required double room, required String title}) {
    final wide = lens.wide, seen = [for (final one in piece.lines) if (one.to >= span.from && one.from <= span.to) one];
    if (seen.isEmpty) {
      track(0, '$title: none here');
      return;
    }
    double x(num place) => span.xOf(place.toDouble(), wide);
    // With names if they fit into a few rows, else without, and else only how many there are.
    var hasNames = seen.length <= 120;
    var (:placed, :rows) = hasNames ? _inRows(layer, seen, min(6, max(1, room ~/ 32)), hasNames: true) : (placed: const <(Line, int)>[], rows: 0);
    if (placed.length < seen.length) {
      hasNames = false;
      (:placed, :rows) = seen.length > wide / 5 ? (placed: const [], rows: 0) : _inRows(layer, seen, max(1, room ~/ 9), hasNames: false);
    }
    if (placed.length < seen.length) {
      final counted = _counted(seen, max(1, wide ~/ 3)), most = counted.most, cells = Cells(canvas);
      final box = track(lens.layers.where((one) => one.isOn).length == 1 ? min(260, room / 2) : min(44, room), '$title, how many in each place',
          'up to ${inGroups(most.round())}${layer.isVariants ? ', grey: did not pass' : ''}');
      paintCounts(cells, box, counted, span.from, span.to, most, look, isOrange: layer.isVariants);
      return cells.paint();
    }
    final step = hasNames ? 32.0 : 9.0, high = hasNames ? 12.0 : 7.0;
    final box = track(rows * step, title, piece.isWithoutParts ? 'their parts show closer' : '');
    final colours = look.colours, plain = Paint()..color = colours.soft, calm = Paint()..color = colours.seriesGrey,
        orange = Paint()..color = colours.seriesOrange, edge = Paint()
      ..color = colours.soft
      ..style = PaintingStyle.stroke
      ..strokeWidth = Shapes.lineRule;
    for (final (one, row) in placed) {
      final top = box.top + row * step, left = x(one.from), right = max(x(one.to), left + 3), middle = top + high / 2,
          whole = Rect.fromLTRB(left, top, right, top + high);
      sheet.marks.add((Rect.fromLTRB(left - 2, top - 2, max(right, left + (hasNames ? 60 : 4)), top + step), one.mark, layer));
      if (layer.isVariants) {
        // One that did not pass is empty, so that nobody needs the colour to see it.
        one.mark.passed == false ? canvas.drawRect(whole.deflate(0.7), edge)
            : canvas.drawRect(whole, layer.kinds.elementAtOrNull(one.mark.kind) == 'same' ? calm : orange);
      } else if (one.blocks.isEmpty) {
        canvas.drawRect(whole, calm);
      } else {
        canvas.drawRect(Rect.fromLTRB(left, middle - 1, right, middle + 1), plain);
        for (final (:from, :to, :isThick) in one.blocks) {
          final inset = isThick || !one.blocks.any((one) => one.isThick) ? 0.0 : high / 4;
          canvas.drawRect(Rect.fromLTRB(x(from), top + inset, max(x(to), x(from) + 1.5), top + high - inset), plain);
        }
      }
      if (hasNames) _words(canvas, _labelOf(layer, one), max(Gaps.xs, left), top + high, colour: colours.text, most: max(60, min(260, lens.wide - left)));
      final picked = lens.picks;
      if (picked?.mark?.at == one.mark.at && picked?.from == layer) _ring(canvas, whole.inflate(2));
    }
  }

  /// Each one in the first row with room for it. Stops when there are too many.
  ({List<(Line, int)> placed, int rows}) _inRows(Layer layer, List<Line> all, int most, {required bool hasNames}) {
    final ends = <double>[], placed = <(Line, int)>[];
    for (final one in all) {
      final left = max(0.0, span.xOf(one.from.toDouble(), lens.wide)), name = hasNames ? min(_labelOf(layer, one).length, 30) * 6.8 + Gaps.s : 2;
      var row = ends.indexWhere((end) => end < left);
      if (row == -1) {
        if (ends.length == most) break;
        row = ends.length;
        ends.add(0);
      }
      ends[row] = max(span.xOf(one.to.toDouble(), lens.wide), left + name);
      placed.add((one, row));
    }
    return (placed: placed, rows: ends.length);
  }

  /// How many lie on each of so many parts of what shows.
  Piece _counted(List<Line> all, int places) {
    final counts = List.filled(places, 0), failed = List.filled(places, 0);
    int placeOf(int at) => ((at - span.from) / span.long * places).floor().clamp(0, places - 1);
    for (final one in all) {
      for (var i = placeOf(one.from); i <= placeOf(max(one.from, one.to - 1)); i++) {
        counts[i]++;
        if (one.mark.passed == false) failed[i]++;
      }
    }
    return Piece({'from': span.from.floor(), 'to': span.to.ceil(), 'places': places, 'counts': counts, 'failed': failed});
  }

  String _labelOf(Layer layer, Line line) {
    if (layer.isVariants) return line.mark.passed == false ? '✕ ${line.name}' : line.name;
    return [line.name, switch (line.mark.strand) { '+' => '→', '-' => '←', _ => '' }].where((one) => one.isNotEmpty).join(' ');
  }

  void _reads(Canvas canvas, Cells cells, Letters letters, Sheet sheet, List<Read> all, Piece piece, Piece? reference, double cell) {
    final box = sheet.reads, step = sheet.step, high = step - (step >= 8 ? 2 : 1), isNear = cell >= leastCell, ratio = glyphs.ratio;
    cells.paint();
    letters.paint();
    canvas
      ..save()
      ..clipRect(box);
    final colours = look.colours, thin = Paint()..color = colours.soft, edge = Paint()
      ..color = colours.soft
      ..style = PaintingStyle.stroke
      ..strokeWidth = 1;
    final ends = Path(), gones = <Rect>[], outlines = <Rect>[], putIn = <Rect>[], first = span.from.floor(), last = span.to.ceil();
    for (final one in all) {
      final top = ((box.top + one.row * step - sheet.down) * ratio).roundToDouble() / ratio, middle = top + high / 2;
      if (top > box.bottom || top + high < box.top || one.to <= first || one.from >= last) continue;
      final isEmpty = !one.isCounted, isPale = one.sure < 10, colour = isPale ? ink.weakSame : ink.same;
      double x(int place) => _x(place.clamp(first, last), cell);
      // The read without what it leaves out.
      var from = one.from;
      void body(int to) {
        if (to <= from || to <= first || from >= last) return;
        isEmpty ? outlines.add(Rect.fromLTRB(x(from) + 0.5, top + 0.5, max(x(to) - 1, x(from) + 1), top + high - 0.5))
            : cells.add(x(from), top, max(x(to) - 1, x(from) + 1), top + high, colour);
      }
      for (final (:isGone, from: start, to: end) in one.parts) {
        body(start);
        from = end;
        if (end <= first || start >= last) continue;
        isGone ? (isNear ? null : gones.add(Rect.fromLTRB(x(start), middle - 1, max(x(end), x(start) + 2), middle + 1)))
            : canvas.drawRect(Rect.fromLTRB(x(start), middle - 0.5, x(end), middle + 0.5), thin);
      }
      body(one.to);
      // A point at the end to which it was read.
      if (step >= 8) {
        final at = one.isBack ? x(one.from) : x(one.to) - 1, by = one.isBack ? -3.0 : 3.0;
        if (at > 0 && at < box.width) ends.addPolygon([Offset(at, top + 1), Offset(at + by, middle), Offset(at, top + high - 1)], true);
      }
      if (isNear && one.letters != null) {
        _readLetters(cells, letters, one, piece, reference, top, high, cell);
      } else {
        for (final place in one.differs) {
          if (place >= first && place < last) cells.add(_x(place, cell), top, max(_x(place + 1, cell), _x(place, cell) + 1.5), top + high, ink.differs);
        }
      }
      for (final place in one.putIn) {
        if (place >= first && place <= last) putIn.add(Rect.fromLTWH(_x(place, cell) - 1.5, top - 1, 2, high + 2));
      }
    }
    final orange = Paint()..color = colours.seriesOrange;
    cells.paint();
    canvas.drawPath(ends, Paint()..color = mix(colours.panel, colours.soft, 0.7));
    for (final one in outlines) {
      canvas.drawRect(one, edge);
    }
    for (final one in gones) {
      canvas.drawRect(one, orange);
    }
    letters.paint();
    for (final one in putIn) {
      canvas
        ..drawRect(one, orange)
        ..drawRect(Rect.fromLTWH(one.left - 1.5, one.top, 5, 1.5), orange)
        ..drawRect(Rect.fromLTWH(one.left - 1.5, one.bottom - 1.5, 5, 1.5), orange);
    }
    canvas.restore();
  }

  void _readLetters(Cells cells, Letters letters, Read one, Piece piece, Piece? reference, double top, double high, double cell) {
    final all = one.letters!, signs = one.signs, start = max(one.from, piece.from), differs = one.differs, known = one.isUnknown ? reference?.letters : null;
    final (from, to) = _seen(start, min(start + all.length, one.to));
    var right = _x(from, cell);
    for (var place = from; place < to; place++) {
      final letter = all.codeUnitAt(place - start), sign = signs?.codeUnitAt(place - start) ?? 32;
      if (letter == 32) {
        right = _x(place + 1, cell);
        continue;
      }
      var isOther = letter == 45 || differs.contains(place);
      // Where the file does not say it, the letters of the reference beside it do.
      if (!isOther && known != null && place >= reference!.from && place < reference.to) {
        final was = known.codeUnitAt(place - reference.from) & ~32;
        isOther = was != letter & ~32 && was != 0x4e;
      }
      final isPale = sign != 32 && sign - 33 < 20, left = right;
      right = _x(place + 1, cell);
      if (isOther || isPale) cells.add(left, top, right, top + high, isOther ? (isPale ? ink.weakDiffers : ink.differs) : ink.weakSame);
      letters.add(letter, (left + right) / 2, top + high / 2, isOther ? (isPale ? ink.onWeakDiffers : ink.onDiffers) : isPale ? ink.onWeakSame : ink.onSame);
    }
  }

  void _paintPicked(Canvas canvas, Sheet sheet, double cell) {
    final read = lens.picks?.name == lens.sequence?.name ? lens.picks?.read : null,
        one = read == null ? null : sheet._all.where((one) => one.at == read).firstOrNull;
    if (one == null) return;
    final top = sheet.reads.top + one.row * sheet.step - sheet.down;
    canvas
      ..save()
      ..clipRect(sheet.reads);
    _ring(canvas, Rect.fromLTRB(max(-4, _x(one.from, cell)), top - 1, min(sheet.reads.width + 4, _x(one.to, cell)), top + sheet.step - 1));
    canvas.restore();
  }

  void _ring(Canvas canvas, Rect box) => canvas.drawRect(box, Paint()
    ..color = look.colours.main
    ..style = PaintingStyle.stroke
    ..strokeWidth = Shapes.lineChosen);

  @override
  bool shouldRepaint(GenomePainter old) => old.lens != lens || old.ink != ink || old.span != span || old.glyphs != glyphs;
}

/// Lines and numbers above, counted from 1. Close by, a number stands over the middle of its letter.
void paintRuler(Canvas canvas, Size size, Span span, Look look, Printer printer, {required double bottom, double left = 0}) {
  final wide = size.width - left, step = max(1, stepFor(span.long, max(1, wide ~/ 130)).round()), cell = wide / span.long;
  final line = Paint()..color = look.colours.gridStrong;
  for (var place = (span.from / step).floor() * step; place <= span.to + 1; place += step) {
    final number = max(1, place), x = left + span.xOf(number - 1, wide) + (cell >= 2 ? cell / 2 : 0);
    if (x < left || x > size.width) continue;
    canvas.drawRect(Rect.fromLTWH(x.floorToDouble(), _ruler - 4, 1, bottom - _ruler + 4), line);
    final words = printer.of(look, inGroups(number));
    if (x + 4 + words.width <= size.width) words.paint(canvas, Offset(x + 4, 4));
  }
}

/// Goes over the columns of a box, two of them in a logical pixel at most, with the places in each.
void _columns(Rect box, Piece piece, double from, double to, void Function(double left, double right, int first, int last) tell) {
  final many = piece.places > 0 ? piece.places : piece.long, each = piece.long / many, long = to - from;
  if (many == 0 || long <= 0) return;
  final first = max(0, ((from - piece.from) / each).floor()), last = min(many, ((to - piece.from) / each).ceil()), wide = each / long * box.width;
  double x(int at) => box.left + (piece.from + at * each - from) / long * box.width;
  if (wide >= 1) {
    for (var at = first; at < last; at++) {
      tell(x(at), max(x(at + 1) - (wide >= 6 ? 1 : 0), x(at) + 1), at, at + 1);
    }
    return;
  }
  for (var left = x(first).floorToDouble(); left < min(box.right, x(last)); left++) {
    final start = ((from + (left - box.left) / box.width * long - piece.from) / each).floor().clamp(0, many - 1),
        end = ((from + (left + 1 - box.left) / box.width * long - piece.from) / each).ceil().clamp(start + 1, many);
    tell(left, left + 1, start, end);
  }
}

double _lowest(Float64List all, int first, int last) {
  var low = double.infinity;
  for (var at = first; at < last; at++) {
    // What is no number is never lower or higher.
    if (all[at] < low) low = all[at];
  }
  return low;
}

double _highest(Float64List all, int first, int last) {
  var high = double.negativeInfinity;
  for (var at = first; at < last; at++) {
    if (all[at] > high) high = all[at];
  }
  return high;
}

/// How often the place that was read most often was read, among those that show.
double highestOf(Piece piece, double from, double to) {
  final all = piece.depth ?? piece.high;
  if (all == null || all.isEmpty) return 1;
  final each = piece.long / all.length, first = ((from - piece.from) / each).floor().clamp(0, all.length - 1),
      last = ((to - piece.from) / each).ceil().clamp(first + 1, all.length);
  return max(1, _highest(all, first, last));
}

/// Up to the lowest in the full colour, and from there to the highest in a calmer one.
void paintDepth(Cells cells, Rect box, Piece piece, double from, double to, double most, Look look, {bool isCalm = false}) {
  final high = piece.depth ?? piece.high, low = piece.depth ?? piece.low;
  if (high == null || low == null) return;
  final colours = look.colours, full = (isCalm ? colours.seriesGrey : colours.seriesBlue).toARGB32(),
      light = mix(colours.panel, isCalm ? colours.seriesGrey : colours.seriesBlue, 0.55).toARGB32();
  _columns(box, piece, from, to, (left, right, first, last) {
    final least = _lowest(low, first, last) / most * box.height, top = _highest(high, first, last) / most * box.height;
    if (top > least) cells.add(left, box.bottom - min(box.height, max(1, top)), right, box.bottom - least, light);
    if (least > 0) cells.add(left, box.bottom - min(box.height, least), right, box.bottom, full);
  });
}

/// Orange lines at the bottom of a box. Where several fall together, the line is higher.
void paintTicks(Cells cells, Rect box, Iterable<double> at, Look look, {double high = 10}) {
  final many = List.filled(box.width ~/ 2 + 1, 0), orange = look.colours.seriesOrange.toARGB32();
  for (final x in at) {
    if (x >= 0 && x < box.width) many[x ~/ 2]++;
  }
  final most = many.fold(1, max);
  for (final (i, one) in many.indexed) {
    if (one > 0) cells.add(box.left + i * 2, box.bottom - 2 - (high - 2) * one / most, box.left + i * 2 + 2, box.bottom, orange);
  }
}

/// The ones that did not pass are grey, on top of the others.
void paintCounts(Cells cells, Rect box, Piece piece, double from, double to, double most, Look look, {required bool isOrange}) {
  final all = piece.counts, failed = piece.failed;
  if (all == null) return;
  final colours = look.colours, main = (isOrange ? colours.seriesOrange : colours.seriesBlue).toARGB32(), grey = colours.seriesGrey.toARGB32();
  _columns(box, piece, from, to, (left, right, first, last) {
    final many = _highest(all, first, last), not = failed == null ? 0.0 : min(many, _highest(failed, first, last));
    if (many <= 0) return;
    final top = box.bottom - max(1.0, many / most * box.height), middle = box.bottom - (many - not) / most * box.height;
    cells.add(left, middle, right, box.bottom, main);
    if (not > 0) cells.add(left, top, right, max(middle, top + 1), grey);
  });
}

const _around = 50;

/// The share of G and C: a band from the lowest to the highest, and a line for all of them together.
void paintShare(Canvas canvas, Cells cells, Rect box, Piece piece, double from, double to, Look look, Printer? printer, {bool hasScale = false}) {
  final colours = look.colours, band = colours.seriesCalm.toARGB32(), grey = colours.seriesGrey.toARGB32();
  double y(double share) => box.bottom - share * box.height;
  if (hasScale && printer != null) {
    for (final share in const [0.25, 0.5, 0.75]) {
      canvas.drawRect(Rect.fromLTWH(box.left, y(share).floorToDouble(), box.width, 1), Paint()..color = colours.gridStrong);
    }
  }
  final sums = piece.letters == null ? null : (_sums[piece] ??= _sumsOf(piece.letters!)), line = Path();
  var isOn = false;
  void point(double x, double? share) {
    if (share == null) {
      isOn = false;
      return;
    }
    isOn ? line.lineTo(x, y(share)) : line.moveTo(x, y(share));
    isOn = true;
  }
  _columns(box, piece, from, to, (left, right, first, last) {
    if (sums != null) {
      // Single letters say nothing about a share, so those around them count too.
      final start = max(0, first - _around), end = min(piece.long, last + _around);
      final known = sums.known[end] - sums.known[start], unknown = last - first - (sums.known[last] - sums.known[first]);
      if (unknown > 0) cells.add(left, box.top, right, box.bottom, mix(colours.panel, colours.seriesGrey, 0.35).toARGB32());
      point((left + right) / 2, known == 0 ? null : (sums.strong[end] - sums.strong[start]) / known);
      return;
    }
    final unknown = piece.unknown == null ? 0 : _highest(piece.unknown!, first, last), low = _lowest(piece.low!, first, last),
        high = _highest(piece.high!, first, last);
    if (unknown > 0) {
      // Many unknown letters fill the place, and a few stand as a mark at the bottom.
      unknown >= 0.5 ? cells.add(left, box.top, right, box.bottom, mix(colours.panel, colours.seriesGrey, 0.35).toARGB32())
          : cells.add(left, box.bottom - 3, max(right, left + 2), box.bottom, grey);
    }
    if (low.isFinite) cells.add(left, y(high), right, max(y(low), y(high) + 1), band);
    var sum = 0.0, many = 0;
    for (var at = first; at < last; at++) {
      if (!piece.share![at].isNaN) {
        sum += piece.share![at];
        many++;
      }
    }
    point((left + right) / 2, many == 0 ? null : sum / many);
  });
  cells.paint();
  canvas.drawPath(line, Paint()
    ..color = colours.seriesBlue
    ..style = PaintingStyle.stroke
    ..strokeWidth = Shapes.linePicture);
  if (hasScale && printer != null) {
    for (final share in const [0.25, 0.5, 0.75]) {
      printer.of(look, '${(share * 100).round()}%').paint(canvas, Offset(box.left + Gaps.s, y(share) - Fonts.small - 5));
    }
  }
}

final _sums = Expando<({Int32List strong, Int32List known})>();

/// How many letters up to each place are G or C, and how many are known.
({Int32List strong, Int32List known}) _sumsOf(String letters) {
  final strong = Int32List(letters.length + 1), known = Int32List(letters.length + 1);
  for (var i = 0; i < letters.length; i++) {
    final letter = letters.codeUnitAt(i) & ~32, isStrong = letter == 0x43 || letter == 0x47 || letter == 0x53;
    strong[i + 1] = strong[i] + (isStrong ? 1 : 0);
    known[i + 1] = known[i] + (isStrong || letter == 0x41 || letter == 0x54 || letter == 0x55 ? 1 : 0);
  }
  return (strong: strong, known: known);
}
