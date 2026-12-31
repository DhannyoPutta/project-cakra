// Text from line to line: a log, a story, code. Only the lines around what shows are here, also of
// a file with millions of them. Where one is in the file is counted in bytes, because nobody knows
// the number of a line in the middle before all of them were counted.

import 'dart:async';
import 'dart:math';

import 'package:flutter/widgets.dart';

import '../../core/door.dart';
import '../../panel/sift.dart' show HeavyRead;
import '../../parts/button.dart';
import '../../parts/choice.dart';
import '../../parts/field.dart';
import '../../state.dart' show inGroups, listOf;
import '../around.dart';
import '../lens.dart';
import '../span.dart';
import 'lines_sides.dart';
import 'lines_view.dart';

/// One line. `at` is the byte where it begins.
extension type Line(Json json) {
  int get at => json['at'];
  String get text => json['text'];

  /// Only its start is here.
  bool get isCut => json['is_cut'];

  /// `error`, `warning`, `info` or `debug`, if it says one.
  String? get level => json['level'];

  /// With `#` for each number.
  String get kind => json['kind'];
  int? get number => json['number'];
}

/// How many lines have each level.
extension type Levels(Json json) {
  int of(String level) => json[level];
  int get all => json.values.fold(0, (all, one) => all + (one as int));
  bool get hasSome => all > of('none');
}

/// What is known once all of the file was read.
extension type Sum(Json json) {
  int get lines => json['lines'];
  Levels get levels => Levels(json['levels']);

  /// The file cut into parts of the same size.
  List<Levels> get places => listOf(json['places'], Levels.new);
  List<({String text, int count})> get kinds => listOf(json['kinds'], (one) => (text: one['text'] as String, count: one['count'] as int));
}

/// Which lines somebody wants to see. All of them if it says nothing.
typedef Only = ({String? level, String? kind});

class LinesLens extends Lens {
  LinesLens(this.thing) : span = Span(max(1, thing.about.bytes).toDouble(), to: 1) {
    span.addListener(_onSpan);
    unawaited(_begin());
  }

  final OneThing thing;

  /// What shows, in bytes. The view says it, and the strip below can ask for another place.
  final Span span;
  final _newest = Newest(), _signal = Signal();
  bool _isGone = false;

  /// Those around what shows, one after the other in the file, and from which byte to which.
  List<Line> rows = [];
  int from = 0, to = 0;

  /// The first line that shows, and how far it is above the edge. The view keeps it right.
  int top = 0;
  double past = 0;

  Sum? sum;
  List<Levels> places = const [];

  /// To read all of the file is a lot, and this is how much. Nobody said yes to it yet.
  HeavyRead? asks;
  bool _knows = false;
  String? trouble;

  Only _only = (level: null, kind: null);
  Only get only => _only;
  bool get isAll => _only == (level: null, kind: null);

  /// What somebody looks for, and what came of it.
  String find = '';
  String? said;
  bool isLooking = false;

  /// Long lines go on below. A log is easier to read without that.
  bool? _wraps;
  bool get wraps => _wraps ?? !(sum?.levels.hasSome ?? rows.any((one) => one.level != null));

  Line? line;

  int get bytes => thing.about.bytes;

  static const _some = 200, _most = 3000;

  Json get _filter => {'level': ?_only.level, 'kind': ?_only.kind};

  Future<Json?> _ask(Json ask, {required Signal signal}) async {
    final got = await thing.ask({...ask, if (ask['is'] != 'sum') 'only': _filter}, knows: _knows, signal: signal);
    asks = got['asks'] == null ? null : HeavyRead(got['asks']);
    return asks == null ? got : null;
  }

  Future<void> _begin() async {
    await _goTo(0, high: 0);
    await _count();
  }

  Future<void> _count() async {
    try {
      final got = await _ask({'is': 'sum'}, signal: _signal);
      if (_isGone) return;
      if (got != null) {
        sum = Sum(got);
        places = sum!.places;
        // Now the lines that are here have their numbers too.
        if (!_newest.isBusy) await _newest.ask((signal) async {
          final again = rows.isEmpty ? null : await _ask({'is': 'from', 'from': from, 'most': rows.length}, signal: signal);
          if (again != null) rows = listOf(again['lines'], Line.new);
        });
        if (line?.number == null) line = rows.where((one) => one.at == line?.at).firstOrNull ?? line;
      }
    } on Object catch (error) {
      if (_isGone) return;
      trouble = wordsOf(error);
    }
    if (!_isGone) tell();
  }

  /// Somebody knows how much there is to read, and wants it.
  void sayYes() {
    _knows = true;
    asks = null;
    tell();
    unawaited(() async {
      if (sum == null) await _count();
      await _goTo(span.from.round());
    }());
  }

  /// Reads the lines around a place. That one is so far below the edge, in points.
  Future<void> _goTo(int at, {double high = 0, bool isPicked = false}) => _newest.ask((signal) async {
    try {
      final after = await _ask({'is': 'from', 'from': at, 'most': _some}, signal: signal);
      if (after == null) return tell();
      final start = after['from'] as int, before = start == 0 ? null : await _ask({'is': 'before', 'before': start, 'most': _some ~/ 2}, signal: signal);
      final above = listOf(before?['lines'] ?? const [], Line.new);
      rows = [...above, ...listOf(after['lines'], Line.new)];
      from = before?['from'] ?? start;
      to = after['to'];
      top = min(above.length, max(0, rows.length - 1));
      past = -high;
      if (isPicked) line = rows.where((one) => one.at == at).firstOrNull;
      trouble = null;
    } on Object catch (error) {
      if (_isGone || signal.isOver) return;
      trouble = wordsOf(error);
    }
    tell();
  });

  /// The view has only so many more lines on one side.
  void grow({required bool isUp}) {
    if (_newest.isBusy || (isUp ? from == 0 : to >= bytes) || rows.isEmpty) return;
    unawaited(_grow(isUp));
  }

  Future<void> _grow(bool isUp) => _newest.ask((signal) async {
    final was = rows;
    try {
      final got = await _ask(isUp ? {'is': 'before', 'before': from, 'most': _some} : {'is': 'from', 'from': to, 'most': _some}, signal: signal);
      if (got == null || !identical(was, rows)) return;
      final more = listOf(got['lines'], Line.new);
      if (isUp) {
        rows = [...more, ...rows];
        from = got['from'];
        top += more.length;
        if (rows.length > _most) {
          rows = rows.sublist(0, _most);
          to = _endOf(was, rows.last);
        }
      } else {
        rows = [...rows, ...more];
        to = got['to'];
        final gone = min(top, rows.length - _most);
        if (gone > 0) {
          rows = rows.sublist(gone);
          from = rows.first.at;
          top -= gone;
        }
      }
    } on Object catch (error) {
      if (_isGone || signal.isOver) return;
      trouble = wordsOf(error);
    }
    tell();
  });

  /// Where the line after this one begins.
  static int _endOf(List<Line> all, Line last) => all.where((one) => one.at > last.at).firstOrNull?.at ?? last.at + 1;

  bool _isOwn = false;

  /// From which byte to which the view shows now.
  void sees(int from, int to) {
    _isOwn = true;
    span.show(from.toDouble(), max(from + 1, to).toDouble());
    _isOwn = false;
  }

  void _onSpan() => _isOwn ? null : unawaited(_goTo(span.from.round()));

  /// Only these lines. The one that is picked, or the first that shows, stays where it is.
  set only(Only next) {
    if (next == _only) return;
    final at = line != null && _isSeen(line!) ? line!.at : span.from.round();
    _only = next;
    said = null;
    unawaited(_goTo(at));
    tell();
  }

  bool _isSeen(Line line) => line.at >= span.from && line.at < span.to;
  bool get isPickedSeen => line == null || _isSeen(line!);

  void pick(Line? next) {
    line = next;
    said = null;
    tell();
  }

  /// Brings what is picked back into view.
  void bring() => line == null ? null : unawaited(_goTo(line!.at, high: 80));

  void scrollBy(double by) {
    past += by;
    tell();
  }

  void toStart() => unawaited(_goTo(0));
  void toEnd() => unawaited(_goTo(bytes, high: double.infinity));

  /// The next line with the words in the search, or the next error without any.
  Future<void> next(int by) async {
    if (isLooking) return;
    isLooking = true;
    tell();
    try {
      final from = switch (line) { final line? => by > 0 ? line.at + 1 : line.at, _ => by > 0 ? span.from.round() : span.to.round() };
      final got = await thing.ask({
        'is': 'find', 'words': find, 'from': from, 'back': by < 0, 'only': find.isEmpty ? {..._filter, 'level': 'error'} : _filter,
      }, knows: _knows, signal: _signal);
      if (got['asks'] case final Json much) {
        asks = HeavyRead(much);
      } else if (got['at'] case final int at) {
        said = null;
        await _goTo(at, high: 80, isPicked: true);
      } else {
        said = 'No ${find.isEmpty ? 'error' : 'line with this'} ${by > 0 ? 'below' : 'above'}.';
      }
    } on Object catch (error) {
      if (_isGone) return;
      trouble = wordsOf(error);
    }
    isLooking = false;
    if (!_isGone) tell();
  }

  @override
  String get words => said ?? (sum == null ? sizeWords(bytes) : switch (_only) {
    (level: null, kind: null) => '${inGroups(sum!.lines)} ${sum!.lines == 1 ? 'line' : 'lines'}',
    (:final level?, kind: _) => '${inGroups(sum!.levels.of(level))} of ${inGroups(sum!.lines)} lines',
    _ => '${inGroups(sum!.kinds.where((one) => one.text == _only.kind).firstOrNull?.count ?? 1)} of ${inGroups(sum!.lines)} lines',
  });

  @override
  Widget stage(BuildContext context) => LinesView(this);
  @override
  Widget groups(BuildContext context) => LinesGroups(this);
  @override
  Widget overview(BuildContext context) => LinesOverview(this);
  @override
  Widget picked(BuildContext context) => LinesPicked(this);

  @override
  List<Widget> tools(BuildContext context) => [
    TextField(
      words: 'Find in the text', hint: 'Find', value: find, isSearch: true, isLow: true, width: 160,
      onType: (words) {
        find = words;
        tell();
      },
      onEnter: () => unawaited(next(1)),
    ),
    if (find.isNotEmpty || (sum?.levels.of('error') ?? 0) > 0) ...[
      Button(find.isEmpty ? 'Error before' : 'Before', isLow: true, hint: 'Shift and N', isOff: isLooking, onPress: () => unawaited(next(-1))),
      Button(find.isEmpty ? 'Next error' : 'Next', isLow: true, hint: 'N', isOff: isLooking, onPress: () => unawaited(next(1))),
    ],
    Tick('Wrap', isOn: wraps, onTurn: (isOn) {
      _wraps = isOn;
      tell();
    }),
  ];

  @override
  bool onKey(KeyEvent event) {
    final letter = event.character;
    if (letter != 'n' && letter != 'N') return false;
    unawaited(next(letter == 'n' ? 1 : -1));
    return true;
  }

  @override
  void dispose() {
    _isGone = true;
    _signal.abort();
    _newest.dispose();
    span.dispose();
    super.dispose();
  }
}
