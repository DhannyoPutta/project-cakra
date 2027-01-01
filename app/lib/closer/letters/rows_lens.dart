// Sequences that were written below each other so that what belongs together stands in the same
// column (an alignment), and how much stayed the same in each column.

import 'dart:async';
import 'dart:math';

import 'package:flutter/widgets.dart';

import '../../core/door.dart';
import '../../core/here.dart';
import '../../look/mixing.dart';
import '../../look/theme.dart';
import '../../look/wear.dart';
import '../../parts/button.dart';
import '../../parts/chart/words.dart' show percentWords;
import '../../parts/choice.dart';
import '../../parts/field.dart';
import '../../parts/scrolled.dart';
import '../../state.dart' show inGroups, large, sentence;
import '../around.dart';
import '../lens.dart';
import '../span.dart';
import 'along.dart';
import 'genome_view.dart' show paintDepth, paintRuler;
import 'ink.dart';
import 'searching.dart';
import 'told.dart';

/// A part of the rows: each letter, or in each place a sign for how much of it differs.
class Block {
  Block(Json said, this.first)
    : from = said['from'], to = said['to'], places = said['places'] ?? 0, most = said['most'], same = Piece({
        'from': said['from'], 'to': said['to'], 'places': said['places'] ?? said['to'] - said['from'], 'low': said['low'] ?? said['same'], 'high': said['same'],
      }),
      rows = [for (final one in said['rows'] as List) ((one as Json)['letters'] ?? one['differs']) as String];
  final int from, to, places, first;
  final List<String> rows;

  /// The letter that most rows have, for each column. Nothing from far away.
  final String? most;

  /// Which share of the rows has that one, from the lowest to the average of each place.
  final Piece same;
  bool get hasLetters => most != null;
}

class RowsLens extends Lens with Searching {
  RowsLens(this.thing, this.sum) : many = sum['many'], all = sum['longest'] {
    span = Span(max(1, all).toDouble(), least: min(10, max(1, all)).toDouble());
    for (final one in sequencesOf(sum)) {
      _names[one.of] = one.name;
    }
    span.addListener(_want);
    down.addListener(_want);
    unawaited(_askWhole());
  }

  final OneThing thing;
  final Json sum;

  /// How many rows, and how many columns.
  final int many, all;
  bool get isProtein => sum['letters'] == 'protein';
  late final Span span;
  final down = Down();

  /// All columns from far away, and what shows.
  Block? whole, now;
  String? trouble;
  final _newest = Newest(), _named = Newest();
  final _names = <int, String>{};
  String nameOf(int row) => _names[row] ?? '…';

  /// Only what differs has a colour, or each letter its own.
  bool _isByLetter = false;
  bool get isByLetter => _isByLetter;
  set isByLetter(bool value) {
    _isByLetter = value;
    tell();
  }

  // What shows.

  static const names = 150.0, head = 118.0, _mostRows = 400, _mostNear = 4000;
  Size _room = Size.zero;
  double get wide => max(1, _room.width - names);
  double get cell => wide / span.long;
  bool get isNear => cell >= leastCell;

  /// So high is the part with the rows, and each of them.
  double get high => max(0, _room.height - head - 24);
  double get step => isNear ? rowOfLetters : (high / max(1, many)).clamp(5.0, rowOfLetters);

  void sees(Size room) {
    _room = room;
    _want();
    tell();
  }

  Future<void> _askWhole() async {
    try {
      whole = Block(await thing.ask({'is': 'rows', 'from': 0, 'to': all, 'places': 1000, 'first': 0, 'most': 1}), 0);
    } on Object catch (error) {
      trouble = wordsOf(error);
    }
    tell();
  }

  (int, int) get _rows {
    down.most = max(0, many * step - high);
    final first = (min(down.value, down.most) / step).floor();
    return (first, min(many, first + (high / step).ceil() + 1));
  }

  bool get _fits {
    final now = this.now;
    if (now == null) return false;
    final (first, last) = _rows;
    return now.from <= span.from && now.to >= min(all, span.to) && now.first <= first && now.first + now.rows.length >= last
        && (now.hasLetters || span.long > _mostNear && (now.to - now.from) / now.places <= 1.6 * max(1, span.long / wide));
  }

  void _want() {
    if (_room.width <= names || _fits) return;
    unawaited(_newest.ask((signal) async {
      if (_fits) return;
      final (first, last) = _rows;
      final start = max(0, first - 40), isNear = span.long <= _mostNear;
      final long = min(all, isNear ? _mostNear : (2 * span.long).ceil()), from = ((span.from + span.to - long) / 2).clamp(0, all - long).floor();
      try {
        final said = await thing.ask({
          'is': 'rows', 'from': from, 'to': from + long, 'places': (wide * long / span.long).round().clamp(1, _mostNear), 'first': start,
          'most': min(_mostRows, last + 40 - start),
        }, signal: signal);
        if (isGone) return;
        if (said['asks'] != null) {
          trouble = Searching.tooMuch;
        } else {
          now = Block(said, start);
          trouble = null;
        }
      } on Object catch (error) {
        if (signal.isOver || isGone) return;
        trouble = wordsOf(error);
      }
      tell();
    }));
    final missing = [for (var (row, last) = _rows; row < last; row++) if (!_names.containsKey(row)) row].firstOrNull;
    if (missing != null) unawaited(_named.ask((signal) async {
      for (final one in sequencesOf(await thing.ask({'is': 'names', 'words': '', 'from': max(0, missing - 200)}, signal: signal))) {
        _names[one.of] = one.name;
      }
      tell();
    }));
  }

  // What is picked.

  ({int row, int at})? picks;
  void pick(int row, int at) {
    picks = (row: row, at: at);
    tell();
  }

  bool get isPickedSeen {
    final (first, last) = _rows;
    return picks != null && picks!.at >= span.from.floor() && picks!.at < span.to && picks!.row >= first && picks!.row < last;
  }

  void bring(int row, int at) {
    if (at < span.from || at + 1 > span.to) span.show(at + 0.5 - span.long / 2, at + 0.5 + span.long / 2);
    final top = row * step;
    down.most = max(0, many * step - high);
    if (top < down.value || top + step > down.value + high) down.value = (top - high / 2).clamp(0, down.most);
    tell();
  }

  /// The next column in which not all rows have the same letter.
  Future<void> toNext(int by) async {
    var at = (picks?.at ?? (by > 0 ? span.from.ceil() - 1 : span.to.floor())) + by;
    while (at >= 0 && at < all) {
      // Where nothing differs from far away, nothing has to be read.
      final far = whole?.same, place = far == null ? 0 : ((at - far.from) * far.places / far.long).floor().clamp(0, far.places - 1);
      if (far != null && far.low![place] == 1) {
        at = by > 0 ? max(at + 1, far.startOf(place + 1).ceil()) : min(at - 1, far.startOf(place).ceil() - 1);
        continue;
      }
      final from = by > 0 ? at : max(0, at - 999), to = by > 0 ? min(all, at + 1000) : at + 1;
      final same = Block(await thing.ask({'is': 'rows', 'from': from, 'to': to, 'places': 1, 'first': 0, 'most': 1}), 0).same;
      if (isGone) return;
      for (; at >= from && at < to; at += by) {
        if (same.high![at - from] < 1) {
          final row = picks?.row ?? _rows.$1;
          pick(row, at);
          bring(row, at);
          return say(null);
        }
      }
    }
    say(by > 0 ? 'None after this' : 'None before this');
  }

  @override
  Future<String?> searchFor(String typed, {required bool isBack}) async {
    if (placeIn(typed) case (name: null, :final from, to: _)) {
      if (from >= all) return 'There is no such column';
      pick(picks?.row ?? 0, from);
      bring(picks!.row, from);
      return '';
    }
    final named = sequencesOf(await thing.ask({'is': 'names', 'words': typed}));
    if (named.isNotEmpty) {
      final next = named.where((one) => one.of > (picks?.row ?? -1)).firstOrNull ?? named.first;
      pick(next.of, picks?.at ?? span.from.floor());
      bring(next.of, picks!.at);
      return named.length == 1 ? '' : 'Enter goes to the next one';
    }
    final here = picks, got = await thing.ask({
      'is': 'find', 'letters': typed.replaceAll(RegExp(r'\s'), ''), 'of': here?.row ?? 0, 'from': here == null ? 0 : max(0, here.at + (isBack ? 0 : 1)),
      'back': isBack,
    });
    if (got['asks'] != null) return Searching.tooMuch;
    final hit = got['hit'] as Json?;
    if (hit == null) return here == null ? null : 'Not after this';
    pick(hit['of'], hit['from']);
    bring(hit['of'], hit['from']);
    return hit['is_across'] ? 'Found on the opposite strand' : 'Found';
  }

  @override
  String get words => '${inGroups(many)} sequences below each other, ${inGroups(all)} columns';

  @override
  String? get name => thing.thing.name;

  @override
  List<Widget> tools(BuildContext context) => [
    ...searchTools(context, words: 'Find a name, a column or letters', hint: 'Name, column, letters'),
    OneOf<bool>(
      words: 'What has a colour', isLow: true, value: isByLetter, onPick: (value) => isByLetter = value,
      all: const [(false, 'What differs'), (true, 'Each letter')]),
    zoomTools(span),
  ];

  @override
  Widget stage(BuildContext context) => RowsView(this);
  @override
  Widget groups(BuildContext context) => _RowsGroups(this);
  @override
  Widget overview(BuildContext context) => _RowsOverview(this);
  @override
  Widget picked(BuildContext context) => _RowsPicked(this);

  @override
  bool onKey(KeyEvent event) {
    switch (event.character) {
      case 'n': unawaited(toNext(1));
      case 'N': unawaited(toNext(-1));
      default: return Searching.onZoomKey(event, span);
    }
    return true;
  }

  @override
  void dispose() {
    _newest.dispose();
    _named.dispose();
    span.dispose();
    down.dispose();
    super.dispose();
  }
}

class RowsView extends StatefulWidget {
  const RowsView(this.lens, {super.key});
  final RowsLens lens;

  @override
  State<RowsView> createState() => _RowsViewState();
}

class _RowsViewState extends State<RowsView> {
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
      _ink = Ink(look, isProtein: lens.isProtein);
      _printer.dispose();
    }
    if (lens.trouble != null && lens.now == null) return Padding(padding: const EdgeInsets.all(Gaps.l), child: Note(sentence(large(lens.trouble!))));
    return Along(
      span: lens.span, down: lens.down, left: RowsLens.names, about: 'Sequences below each other',
      said: 'Columns ${inGroups(lens.span.from.floor() + 1)} to ${inGroups(lens.span.to.ceil())} of ${inGroups(lens.all)}', onRoom: lens.sees,
      onPick: (at) {
        final row = (at.dy - RowsLens.head + lens.down.value) ~/ lens.step, column = lens.span.placeOf(max(0, at.dx - RowsLens.names), lens.wide).floor();
        if (at.dy >= RowsLens.head && row < lens.many) {
          lens.pick(row, at.dx < RowsLens.names ? lens.picks?.at ?? column : min(column, lens.all - 1));
        } else if (at.dx >= RowsLens.names) {
          lens.pick(lens.picks?.row ?? lens._rows.$1, min(column, lens.all - 1));
        }
      },
      painter: RowsPainter(lens, _ink!, _printer, Glyphs.of(MediaQuery.devicePixelRatioOf(context))),
    );
  }
}

class RowsPainter extends CustomPainter {
  RowsPainter(this.lens, this.ink, this.printer, this.glyphs) : super(repaint: Listenable.merge([lens, lens.span, lens.down]));
  final RowsLens lens;
  final Ink ink;
  final Printer printer;
  final Glyphs glyphs;

  static const _left = RowsLens.names, _chart = 44.0;

  @override
  void paint(Canvas canvas, Size size) {
    canvas.clipRect(Offset.zero & size);
    final look = ink.look, colours = look.colours, span = lens.span, wide = size.width - _left, bottom = size.height - 22;
    if (wide < 2) return;
    final cell = wide / span.long, ratio = glyphs.ratio, step = lens.step, block = lens.now, cells = Cells(canvas), letters = Letters(canvas, glyphs);
    void words(String words, double x, double y, {Color? colour, double most = double.infinity}) =>
        printer.of(look, words, colour: colour, most: most).paint(canvas, Offset(x, y));
    double x(int place) => _left + ((place - span.from) * cell * ratio).roundToDouble() / ratio;
    canvas.drawRect(Rect.fromLTWH(_left - 1, 0, 1, bottom), Paint()..color = colours.edge);
    paintRuler(canvas, size, span, look, printer, bottom: bottom, left: _left);
    words('How many rows have', Gaps.s, 38);
    words('the same letter', Gaps.s, 53);
    words('Most rows have', Gaps.s, 82);
    final isOwn = block != null && block.from <= span.from && block.to >= min(lens.all, span.to);
    canvas
      ..save()
      ..clipRect(Rect.fromLTRB(_left, 0, size.width, bottom));
    final chart = Rect.fromLTWH(_left, 30, wide, _chart);
    if (isOwn ? block.same : lens.whole?.same case final same?) paintDepth(cells, chart, same, span.from, span.to, 1, look);
    if (isOwn) {
      final first = max(block.from, span.from.floor()), last = min(block.to, span.to.ceil()), isNear = cell >= leastCell, gap = cell >= 6 ? 1 : 0;
      if (block.most case final most?) {
        for (var at = first; at < last; at++) {
          final letter = most.codeUnitAt(at - block.from);
          if (letter == 45) continue;
          cells.add(x(at), 82, max(x(at + 1) - gap, x(at) + 1), 82 + rowOfLetters, ink.cellOf(letter));
          if (isNear) letters.add(letter, (x(at) + x(at + 1) - gap) / 2, 82 + rowOfLetters / 2, ink.onCell(letter));
        }
      }
      cells.paint();
      letters.paint();
      canvas.clipRect(Rect.fromLTRB(_left, RowsLens.head, size.width, bottom));
      final high = step - (step >= 8 ? 2 : 1), steps = [for (var i = 0; i < 10; i++) mix(colours.seriesCalm, colours.seriesOrange,
          i == 0 ? 0 : 0.35 + i / 9 * 0.65).toARGB32()];
      for (final (i, row) in block.rows.indexed) {
        final top = RowsLens.head + (block.first + i) * step - lens.down.value;
        if (top > bottom || top + step < RowsLens.head) continue;
        if (block.most case final most?) {
          for (var at = first; at < last; at++) {
            final letter = row.codeUnitAt(at - block.from), isGap = letter == 45 || letter == 46, usual = most.codeUnitAt(at - block.from);
            final left = x(at), right = max(x(at + 1) - (lens.isByLetter || isGap ? gap : 0), x(at) + 1);
            // Letters in small have the same meaning.
            final isOther = (letter & ~32) != (usual & ~32);
            if (isGap) {
              if (usual != 45) cells.add(left, top + high / 2 - 0.5, right, top + high / 2 + 0.5, colours.soft.toARGB32());
              continue;
            }
            cells.add(left, top, right, top + high, lens.isByLetter ? ink.cellOf(letter) : isOther ? ink.differs : ink.same);
            if (isNear) letters.add(letter, (left + right) / 2, top + high / 2, lens.isByLetter ? ink.onCell(letter) : isOther ? ink.onDiffers : ink.onSame);
          }
          continue;
        }
        final each = (block.to - block.from) / block.places, from = max(0, ((span.from - block.from) / each).floor()),
            to = min(block.places, ((span.to - block.from) / each).ceil());
        for (var place = from; place < to; place++) {
          final sign = row.codeUnitAt(place), left = _left + (block.from + place * each - span.from) * cell, right = left + max(1, each * cell);
          sign == 45 ? cells.add(left, top + high / 2 - 0.5, right, top + high / 2 + 0.5, colours.soft.toARGB32())
              : cells.add(left, top, right, top + high, steps[sign - 48]);
        }
      }
    }
    cells.paint();
    letters.paint();
    canvas.restore();
    final (first, last) = lens._rows;
    final picked = lens.picks;
    canvas
      ..save()
      ..clipRect(Rect.fromLTRB(0, RowsLens.head, size.width, bottom));
    // Where the rows are thin, only as many names as there is room for.
    final each = max(1, (15 / step).ceil());
    for (var row = first - first % each; row < last; row += each) {
      final top = RowsLens.head + row * step - lens.down.value;
      words(lens.nameOf(row), Gaps.s, top + (min(step, rowOfLetters) - 17) / 2, colour: row == picked?.row ? colours.text : null, most: _left - 2 * Gaps.s);
    }
    if (picked != null) {
      final top = RowsLens.head + picked.row * step - lens.down.value;
      canvas.drawRect(Rect.fromLTRB(1, top - 1, size.width - 1, top + step - 1), _line(1));
    }
    canvas.restore();
    if (picked != null && picked.at >= span.from.floor() && picked.at < span.to) {
      canvas.drawRect(Rect.fromLTRB(max(_left, x(picked.at)), 28, max(x(picked.at + 1), x(picked.at) + 2), bottom), _line(Shapes.lineChosen));
    }
    final said = [
      lens.isByLetter ? 'Each letter has its colour.' : 'Orange: not the letter that most rows have.', 'A line: no letter here (gap).',
      if (lens.down.most > 1) 'More below: drag, or ↑ and ↓.',
    ].join(' ');
    words(said, Gaps.s, bottom + 2, most: size.width - 2 * Gaps.s);
  }

  Paint _line(double wide) => Paint()
    ..color = ink.look.colours.main
    ..style = PaintingStyle.stroke
    ..strokeWidth = wide;

  @override
  bool shouldRepaint(RowsPainter old) => old.lens != lens || old.ink != ink || old.glyphs != glyphs;
}

class _RowsGroups extends StatefulWidget {
  const _RowsGroups(this.lens);
  final RowsLens lens;

  @override
  State<_RowsGroups> createState() => _RowsGroupsState();
}

class _RowsGroupsState extends State<_RowsGroups> {
  String _words = '';
  static const _most = 200;

  @override
  Widget build(BuildContext context) {
    final lens = widget.lens, sum = lens.sum, all = (sum['all'] as int) - (sum['gaps'] as int);
    List<Widget> rows(List<Sequence> some, int many) => [
      for (final one in some.take(_most)) SideRow(one.name, many: inGroups(one.of + 1), isCode: true, isOn: lens.picks?.row == one.of,
          said: one.about.isEmpty ? null : one.about, onPress: () {
        final at = lens.picks?.at ?? lens.span.from.floor();
        lens.pick(one.of, at);
        lens.bring(one.of, at);
      }),
      if (many > min(some.length, _most)) Note('${inGroups(many - min(some.length, _most))} more. The field above finds them.'),
    ];
    return sideOf(about: 'What is in it', [
      Facts([
        Facts.one('letters', inGroups(all)), Facts.one('gaps', percentWords((sum['gaps'] as int) / max(1, sum['all'] as int) * 100)),
        if (sum['strong'] case final num strong when !lens.isProtein) Facts.one('G and C', percentWords(strong * 100)),
      ]),
      for (final one in sum['trouble'] as List) Note(sentence(large('$one'))),
      const SideTitle('Rows'),
      if (lens.many > 12) TextField(
        words: 'Show only rows with this name', hint: 'A name', value: _words, isSearch: true, isLow: true, width: double.infinity,
        onType: (words) => setState(() => _words = words.trim()),
      ),
      if (_words.isEmpty) ...rows(sequencesOf(sum), lens.many) else Load<Json>(
        what: _words, load: (_, signal) => lens.thing.ask({'is': 'names', 'words': _words}, signal: signal),
        builder: (context, found, problem) => Column(crossAxisAlignment: CrossAxisAlignment.stretch, mainAxisSize: MainAxisSize.min, children: [
          if (problem != null) Note(sentence(large(problem))) else if (found != null && found['many'] == 0) const Note('No name has that in it.')
          else if (found != null) ...rows(sequencesOf(found), found['many']),
        ]),
      ),
    ]);
  }
}

class _RowsOverview extends StatelessWidget {
  const _RowsOverview(this.lens);
  final RowsLens lens;

  String get _seen => 'You see columns ${inGroups(lens.span.from.floor() + 1)} to ${inGroups(lens.span.to.ceil())} of ${inGroups(lens.all)}';

  @override
  Widget build(BuildContext context) {
    final look = Look.of(context), soft = look.words(size: Fonts.small, line: Fonts.lineSmall, colour: look.colours.soft);
    return Padding(
      padding: const EdgeInsets.fromLTRB(Gaps.m, Gaps.s, Gaps.m, Gaps.s),
      child: Column(crossAxisAlignment: CrossAxisAlignment.stretch, spacing: Gaps.xs, children: [
        Row(children: [
          Expanded(child: ListenableBuilder(listenable: lens.span, builder: (_, _) => Text(_seen, maxLines: 1, overflow: TextOverflow.ellipsis, style: soft))),
          Text('how many rows have the same letter', style: soft),
        ]),
        Expanded(child: Ribbon(span: lens.span, about: 'All columns', said: (_) => _seen, repaint: lens, paint: (canvas, size, look) {
          final cells = Cells(canvas);
          if (lens.whole case final whole?) paintDepth(cells, Offset.zero & size, whole.same, 0, lens.span.all, 1, look, isCalm: true);
          cells.paint();
          if (lens.picks case final picked?) canvas.drawRect(Rect.fromLTWH(picked.at / lens.all * size.width - 1, 0, 2, size.height),
              Paint()..color = look.colours.main);
        })),
      ]),
    );
  }
}

class _RowsPicked extends StatelessWidget {
  const _RowsPicked(this.lens);
  final RowsLens lens;

  @override
  Widget build(BuildContext context) {
    final picked = lens.picks, look = Look.of(context);
    final onward = Wrap(spacing: Gaps.s, runSpacing: Gaps.s, children: [
      Button('Difference before', isLow: true, hint: 'Shift and N', onPress: () => unawaited(lens.toNext(-1))),
      Button('Next difference', isLow: true, hint: 'N', onPress: () => unawaited(lens.toNext(1))),
    ]);
    if (picked == null) return sideOf(about: 'Picked', [const Note('Click a letter to see what the other rows have in that column.'), onward]);
    final now = lens.now, row = now == null ? -1 : picked.row - now.first, at = now == null ? -1 : picked.at - now.from;
    final letter = now != null && now.hasLetters && row >= 0 && row < now.rows.length && at >= 0 && at < now.to - now.from ? now.rows[row][at] : null;
    return sideOf(about: 'Picked: column ${picked.at + 1} of ${lens.nameOf(picked.row)}', [
      Padding(padding: const EdgeInsets.only(bottom: Gaps.s), child: Text(
        lens.nameOf(picked.row), maxLines: 2, overflow: TextOverflow.ellipsis,
        style: look.words(size: Fonts.calm, line: Fonts.line, weight: Fonts.strong, isCode: true))),
      if (!lens.isPickedSeen) Padding(padding: const EdgeInsets.only(bottom: Gaps.s),
          child: Wrap(spacing: Gaps.s, crossAxisAlignment: WrapCrossAlignment.center, children: [
        Text('It does not show now.', style: look.words(size: Fonts.calm, line: Fonts.line, colour: look.colours.soft)),
        Button('Go there', isLow: true, onPress: () => lens.bring(picked.row, picked.at)),
      ])),
      Facts([Facts.one('column', inGroups(picked.at + 1)), if (letter != null) Facts.one('letter', letter == '-' ? 'none here (gap)' : letter)]),
      const SideTitle('In this column'),
      Load<Json>(
        what: picked.at, load: (_, signal) => lens.thing.ask({'is': 'place', 'at': picked.at}, signal: signal),
        builder: (context, said, problem) => Column(crossAxisAlignment: CrossAxisAlignment.stretch, mainAxisSize: MainAxisSize.min, children: [
          if (problem != null) Note(sentence(large(problem))),
          for (final (i, one) in (said?['letters'] as List? ?? const []).indexed) SideRow(
            (one as List)[0] == '-' ? 'no letter (gap)' : '${one[0]}', many: '${inGroups(one[1])}, ${percentWords(one[1] / lens.many * 100)}',
            share: one[1] / lens.many,
            wrong: i == 0 ? 0 : 1, onPress: null,
          ),
        ]),
      ),
      const SizedBox(height: Gaps.m),
      onward,
    ]);
  }
}
