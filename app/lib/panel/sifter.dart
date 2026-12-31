// Gets the rows of a table from the core, in the order and with the filters of the user.

import 'dart:async';
import 'dart:convert';

import '../core/door.dart';
import '../core/server.dart';
import '../core/teller.dart';
import 'seen.dart';
import 'sift.dart';

/// So long nothing is asked while somebody types.
const _pause = Duration(milliseconds: 250);

/// After so long it says that it works, and can be stopped.
const _slow = Duration(milliseconds: 700);

/// The same as long as a table is, also after something else in the project changed. Not for a
/// large file with data that has other rows now, which nobody counts.
String _whichOf(Seen step) => jsonEncode([step.rows, step.json['results'], step.standing.ranAt]);

/// How a table was seen last, and which one may be read as a whole.
class _Last {
  Sift sift = const Sift();
  String? known;
}

/// Of each table, or it would be another one after a look at the code.
final _seenLast = Expando<Map<String, _Last>>();

/// A table that is large enough that somebody has to say yes before all of it is read.
typedef Before = ({HeavyRead asks, Deed deed, void Function() go});

class Sifter extends Teller {
  Sifter(this._server, this._step, this._result)
    : _own = (_seenLast[_server] ??= {}).putIfAbsent(jsonEncode([_step.name, _result]), _Last.new) {
    _sift = _own.sift;
    _version = _step.version;
    _look();
  }

  final Server _server;

  /// The name of the table. Another one needs another sifter.
  final String _result;
  final _Last _own;
  Seen _step;

  late Sift _sift;
  Rows? _table;
  String? _problem;
  Before? _before;
  bool _isSlow = false;

  /// The one that the rows are from, and what was asked for them.
  ({Sift sift, String? asked}) _shown = (sift: const Sift(), asked: null);

  /// What decides which rows there are, as it is now.
  late String _version;
  String? _asked;

  Signal? _loading;
  Timer? _wait, _tooLong;

  Sift get sift => _sift;

  /// The order and the filters of the rows that are there now.
  Sift get shown => _shown.sift;

  /// The rows until now. They can be of an earlier question while the next ones are on their way.
  Rows? get table => _table;
  String? get problem => _problem;
  Before? get before => _before;

  /// Whether it takes so long that it can be stopped.
  bool get isSlow => _isSlow;

  /// The step as it is now.
  set step(Seen next) {
    _step = next;
    if (_look()) tell();
  }

  /// With `isTyped`, it waits for the next key first.
  void change(Sift next, {bool isTyped = false}) {
    _own.sift = _sift = next;
    _look(isTyped: isTyped);
    tell();
  }

  Json? get _question {
    final question = questionOf(_sift);
    final isPlain = question['sort'] == null && (question['filters'] as List).isEmpty && question['search'] == '';
    return isPlain ? null : question;
  }

  /// Asks for other rows if those that are there do not fit any more. Gives whether they do not.
  bool _look({bool isTyped = false}) {
    final version = _step.version, asked = jsonEncode([version, _question]);
    if (asked == _asked) return false;
    // As many as there were, or the place where somebody reads would be gone.
    final most = version == _version ? null : _table?.rows.length;
    _asked = asked;
    _version = version;
    _drop();
    _before = null;
    if (_shown.asked == asked) {
      // Such as after somebody stopped, or put back what was there.
      _problem = null;
    } else if (isTyped) {
      _wait = Timer(_pause, () => _load(0, most));
    } else {
      unawaited(_load(0, most));
    }
    return true;
  }

  /// Nobody needs what is on its way.
  void _drop() {
    _wait?.cancel();
    _tooLong?.cancel();
    _loading?.abort();
    _loading = null;
    _isSlow = false;
  }

  Future<Json> _read(int from, int? most, Signal signal) {
    final question = _question, about = {'result': _result, 'from': from, 'most': ?most};
    return question == null
        ? _server.read(_step.name, 'rows', about: about, signal: signal)
        : _server.sifted(_step.name, {...about, 'sift': question, 'knows': knows}, signal: signal);
  }

  /// The next rows, or from 0 as many as there are, all new.
  Future<void> _load(int from, [int? most]) async {
    _drop();
    final signal = _loading = Signal(), sift = _sift, asked = _asked, which = _whichOf(_step), isPlain = _question == null;
    _tooLong = Timer(_slow, () {
      _isSlow = true;
      tell();
    });
    Json? next;
    String? problem;
    try {
      next = await _read(from, most, signal);
    } on Object catch (error) {
      problem = wordsOf(error);
    }
    if (signal.isOver) return;
    _drop();
    _problem = problem;
    if (next?['asks'] case final Json asks) {
      _before = (
        asks: HeavyRead(asks),
        deed: deedOf(_shown.sift, sift),
        go: () {
          _own.known = which;
          _before = null;
          tell();
          unawaited(_load(from, most));
        },
      );
    } else if (next != null) {
      if (!isPlain) _own.known = which;
      _shown = (sift: sift, asked: asked);
      _table = from > 0 && _table != null ? _table!.and(Rows(next)) : Rows(next);
    }
    tell();
  }

  /// The next rows, when somebody comes near the end.
  void more() {
    // These rows are of something else as soon as somebody changes it.
    final isSame = _shown.asked == _asked, table = _table;
    if (isSame && _loading == null && _before == null && _problem == null && table != null && table.hasMore) unawaited(_load(table.rows.length));
  }

  /// Back to what shows.
  void stop() {
    _drop();
    _before = null;
    change(_shown.sift);
  }

  /// Whether somebody knows how heavy it is to read all of this table.
  bool get knows => _own.known == _whichOf(_step);
  void know() => _own.known = _whichOf(_step);

  /// Asks before something else reads all of it, such as the list of the values of a column.
  void askFirst(HeavyRead asks, Deed deed, void Function() go) {
    _before = (
      asks: asks,
      deed: deed,
      go: () {
        know();
        _before = null;
        tell();
        go();
      },
    );
    tell();
  }

  @override
  void dispose() {
    _drop();
    super.dispose();
  }
}
