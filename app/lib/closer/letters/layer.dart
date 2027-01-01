// One file with something about a sequence: its letters, the reads on it, or its genes and variants.
// It asks the core for the part that shows and for a little more on both sides.

import 'dart:async';
import 'dart:math';

import '../../core/door.dart';
import '../../panel/sift.dart' show HeavyRead;
import '../lens.dart';
import '../span.dart';
import 'ink.dart' show leastCell;
import 'told.dart';

class Layer {
  Layer(this.thing, this.sum, this._onNews) : kinds = [for (final one in sum['kinds'] as List? ?? const []) (one as Json)['name'] as String];
  final OneThing thing;
  final Json sum;
  final void Function() _onNews;

  /// `fasta`, `sam`, `gff`, `bed` or `vcf`.
  String get kind => thing.about.kind;
  bool get isLetters => kind == 'fasta';
  bool get isReads => kind == 'sam';
  bool get isVariants => kind == 'vcf';
  bool get isMarks => !isLetters && !isReads;
  bool get isProtein => sum['letters'] == 'protein';
  final List<String> kinds;
  bool isOn = true;

  /// Only marks of these kinds, by their numbers, and only variants that passed or did not.
  Set<int>? only;
  bool? passed;
  Json get _filter => {if (isMarks) ...{'kinds': ?only?.toList(), 'passed': ?passed}};

  /// Which of its sequences shows. Nothing if it does not have that one.
  Sequence? sequence;

  /// All of the sequence, and the part around what shows.
  Piece? whole, now;
  String? trouble;

  final _near = Newest(), _far = Newest();
  int _turn = 0;

  /// Single reads show from here on, and the core gives no more at once.
  static const mostReads = 16000, _mostNear = 20000, _mostLetters = 2000;

  Future<Json> ask(Json ask, {bool knows = false, Signal? signal}) => thing.ask(ask, knows: knows, signal: signal);

  /// The sequence with this name, which another file can have written with or without `chr`.
  Future<Sequence?> find(String name) async {
    Sequence? among(List<Sequence> all) => all.where((one) => one.name == name).firstOrNull ?? all.where((one) =>
        plainName(one.name) == plainName(name)).firstOrNull;
    final known = among(sequencesOf(sum));
    if (known != null || sum['many'] <= sequencesOf(sum).length) return known;
    return among(sequencesOf(await ask({'is': 'names', 'words': plainName(name)})));
  }

  Future<void> goTo(Sequence? next) async {
    final turn = ++_turn;
    _near.drop();
    sequence = next;
    whole = now = trouble = null;
    if (next != null) await _askWhole(turn);
  }

  Future<void> goToName(String name) async {
    final turn = ++_turn;
    final next = await find(name);
    if (turn == _turn) await goTo(next);
  }

  /// Somebody chose what counts.
  void again() {
    final next = sequence;
    if (next == null) return;
    now = null;
    unawaited(_askWhole(_turn));
  }

  Json _span(int from, int to, double wide) => {
    'is': 'span', 'of': sequence!.of, 'from': from, 'to': to, 'places': wide.round().clamp(1, 4000), if (isReads) 'rows': 400, ..._filter,
  };

  Future<void> _askWhole(int turn) => _far.ask((signal) async {
    try {
      final said = Piece(await ask(_span(0, sequence!.long, 1000), signal: signal), kinds);
      if (turn != _turn) return;
      whole = said;
      now ??= said;
    } on Object catch (error) {
      if (signal.isOver || turn != _turn) return;
      trouble = wordsOf(error);
    }
    _onNews();
  });

  /// How long a part can be at most so that the core still gives the letters or the reads, for what
  /// shows now. Nothing where it only counts.
  int? _mostFor(Span span, double wide) => switch (kind) {
    'sam' when wide / span.long >= leastCell => _mostLetters, 'sam' || 'fasta' when span.long <= mostReads => _mostNear, _ => null,
  };

  /// Whether all that shows is here, however finely.
  bool covers(Span span) => now != null && now!.from <= span.from && now!.to >= min(span.to, sequence!.long);

  /// Whether what is here is good enough for what shows, also a little beside it.
  bool _fits(Span span, double wide) {
    final now = this.now;
    if (now == null || now.from > span.from || now.to < min(span.to, sequence!.long)) return false;
    final edge = min(span.long, max(0, now.long - span.long)) / 4;
    if (now.from > max(0, span.from - edge) || now.to < min(sequence!.long, span.to + edge)) return false;
    if (now.isCutBefore(span.to)) return false;
    // The reads come if less of it shows.
    if (now.isPart) return now.long <= 3 * span.long;
    final hasIt = switch (_mostFor(span, wide)) {
      null => true, _mostLetters => now.reference != null, _ => isReads ? now.reads != null : now.letters != null,
    };
    return hasIt && (now.places == 0 || now.long / now.places <= 1.6 * max(1, span.long / wide));
  }

  /// This part shows, on a stage that is so wide.
  void want(Span span, double wide, {bool isNarrow = false}) {
    if (sequence == null || !isOn || wide <= 1 || _fits(span, wide)) return;
    final turn = _turn;
    unawaited(_near.ask((signal) async {
      // By now, something else can show.
      if (turn != _turn || _fits(span, wide)) return;
      final most = _mostFor(span, wide)?.toDouble() ?? double.infinity, long = min((isNarrow ? 1.2 : 3) * span.long, most).floor(), all = sequence!.long;
      final from = ((span.from + span.to - long) / 2).clamp(0, max(0, all - long)).floor();
      try {
        final said = Piece(await ask(_span(from, min(all, from + long), wide * long / span.long), signal: signal), kinds);
        if (turn != _turn) return;
        now = said;
        trouble = null;
        // So many reads lie here that those at the side left no room for what shows.
        if (!isNarrow && said.isCutBefore(span.to)) want(span, wide, isNarrow: true);
      } on Object catch (error) {
        if (signal.isOver || turn != _turn) return;
        trouble = wordsOf(error);
      }
      _onNews();
    }));
  }

  // Where many reads differ.

  /// The places, and how many reads differ there. Nothing until they are known.
  List<({int at, int many, int all})>? differs;
  HeavyRead? differsAsks;
  bool hasMoreDiffers = false;

  Future<void> findDiffers({bool knows = false}) async {
    final turn = _turn, of = sequence?.of;
    if (!isReads || of == null || sum['counts']['known'] == 0) return;
    try {
      final said = await ask({'is': 'differs', 'of': of}, knows: knows);
      if (turn != _turn) return;
      differsAsks = said['asks'] == null ? null : HeavyRead(said['asks']);
      if (differsAsks == null) {
        differs = [for (final one in said['places'] as List) (at: (one as List)[0] as int, many: one[1] as int, all: one[2] as int)];
        hasMoreDiffers = said['has_more'];
      }
    } on Object catch (error) {
      if (turn == _turn) trouble = wordsOf(error);
    }
    _onNews();
  }

  void dispose() {
    _turn++;
    _near.dispose();
    _far.dispose();
  }
}
