// What was typed in the code of a step, and how it gets into its file. The file can change
// from outside at any time, so nothing here is ever thrown away without a question.

import 'dart:async';
import 'dart:math';
import 'dart:typed_data';

import '../core/door.dart';
import '../core/server.dart';
import '../core/teller.dart';

/// The code or the story of a step. Without a `version` it cannot be changed here, and `why` says
/// the reason.
extension type CodeRead(Json json) {
  /// How a program is started.
  String? get run => json['run'];
  String? get file => json['file'];
  String? get text => json['text'];
  String? get version => json['version'];
  String? get why => json['why'];
}

/// What is in the file, as far as the app knows.
typedef OnDisk = ({String text, String version});

/// `is_` is `saved`, `saving`, `trouble` with why, or `changed`: the file has something else now,
/// and the user decides. Then `theirs` is that, and `why` is there if it could not be done.
typedef Standing = ({String is_, OnDisk? theirs, String? why});

const Standing _saved = (is_: 'saved', theirs: null, why: null), _saving = (is_: 'saving', theirs: null, why: null);

/// How long nobody has to type before it is saved.
const quiet = Duration(milliseconds: 600);

/// How long to wait before trying again when the core did not answer.
const _again = Duration(seconds: 3);

/// What the user just decided, `mine` or `theirs`. `other` is the text that went.
typedef Kept = ({String which, String other});

/// `Server.saveCode` or `Server.saveStory` for one step.
typedef SaveText = Future<Json> Function({required String text, required String before, String? other});

/// Tells whenever `standing` changed, or the text from outside.
class Edit extends Teller {
  Edit(this._send);

  final SaveText _send;
  String _text = '';
  CodeRead? _last;
  Standing _standing = _saved;
  Kept? _kept;

  /// What the editor wants to have back when it is shown again, such as what Ctrl-Z needs.
  Object? memory;

  /// What somebody began in a form next to the text, and did not put into it yet.
  Object? draft;
  OnDisk? _disk;
  Timer? _timer;
  Future<void>? _busy;

  /// A version that the user decided against, and that did not get into the history yet.
  String? _owed;

  /// Goes up with each save, before and after it.
  int _saves = 0;

  String get text => _text;

  /// How it was when it could last be changed here.
  CodeRead? get last => _last;
  Standing get standing => _standing;

  /// Until somebody types again.
  Kept? get kept => _kept;
  bool get isUnsaved => _disk != null && _text != _disk!.text;

  @override
  bool get isSending => _busy != null;

  void type(String text) {
    _text = text;
    _kept = null;
    if (_standing.is_ == 'changed') return;
    if (!isUnsaved && !isSending) return _stand(_saved);
    _stand(_saving);
    _wait(quiet);
  }

  /// Before the file is read. Gives what to do with what was in it.
  void Function(CodeRead code) reading() {
    final saves = _saves;
    return (code) {
      final text = code.text, version = code.version;
      // From before something of ours got into the file, or just then. A newer one follows.
      if (saves != _saves || text == null || version == null) return;
      _last = code;
      final isNew = _disk?.version != version, now = (text: text, version: version);
      if (_standing.is_ == 'changed') {
        if (isNew) _meet(now);
      } else if (!isUnsaved) {
        _disk = now;
        _text = text;
        if (!isNew) return;
        _kept = null;
        _stand(_saved);
      } else if (isNew) {
        _meet(now);
      } else if (_standing.is_ == 'trouble') {
        _wait(Duration.zero);
      }
    };
  }

  /// Saves what is not saved yet. Gives whether the file has everything now.
  Future<bool> flush() async {
    while (isUnsaved || isSending) {
      if (_standing.is_ == 'changed') return false;
      await (_busy ?? _save());
      if (_standing.is_ == 'trouble') return false;
    }
    return true;
  }

  /// The answer of the user: `mine` or `theirs`. The other one goes into the history.
  Future<void> keep(String which) async {
    final theirs = _standing.theirs, mine = _text, disk = _disk;
    if (_standing.is_ != 'changed' || theirs == null || isSending) return;
    _disk = theirs;
    if (which == 'theirs') _text = theirs.text;
    final other = which == 'mine' ? theirs.text : mine;
    _kept = (which: which, other: other);
    await _save(other: other, undo: (why) {
      // Then the question is still open, and nothing is lost.
      _text = mine;
      _disk = disk;
      _kept = null;
      _standing = (is_: 'changed', theirs: theirs, why: why);
    });
  }

  /// The other answer, right after the first one. The text that goes now is kept as well.
  Future<void> takeOther() async {
    final kept = _kept, now = _text;
    if (kept == null || isUnsaved || _standing.is_ == 'changed' || isSending) return;
    final other = kept.other;
    _text = other;
    _kept = (which: kept.which == 'mine' ? 'theirs' : 'mine', other: now);
    await _save(other: now, undo: (why) {
      _standing = (is_: 'trouble', theirs: null, why: why);
      if (_text == other) {
        _text = now;
        _kept = kept;
      } else {
        // Somebody typed in the meantime, so it goes along with that.
        _owed = now;
      }
      if (isUnsaved) _wait(_again);
    });
  }

  void _stand(Standing standing) {
    _standing = standing;
    tell();
  }

  void _meet(OnDisk theirs) {
    _timer?.cancel();
    _kept = null;
    if (theirs.text != _text) return _stand((is_: 'changed', theirs: theirs, why: null));
    _disk = theirs;
    _stand(_saved);
  }

  void _wait(Duration time) {
    _timer?.cancel();
    if (!isGone) _timer = Timer(time, flush);
  }

  Future<void> _save({String? other, void Function(String why)? undo}) {
    _timer?.cancel();
    final text = _text, left = other ?? _owed;
    _saves++;
    _stand(_saving);
    Future<void> send() async {
      try {
        final written = await _send(text: text, before: _disk!.version, other: left);
        if (written['version'] case final String version) {
          _owed = null;
          _disk = (text: text, version: version);
          _standing = isUnsaved ? _saving : _saved;
          if (isUnsaved) _wait(quiet);
        } else {
          final Json now = written['now'];
          undo?.call('');
          _meet((text: now['text'], version: now['version']));
        }
      } on Object catch (error) {
        final why = wordsOf(error);
        if (undo != null) return undo(why);
        _standing = (is_: 'trouble', theirs: null, why: why);
        // An answer is the same one with another try.
        if (error is! Refusal) _wait(_again);
      }
    }

    return _busy = send().whenComplete(() {
      _busy = null;
      _saves++;
      tell();
    });
  }

  @override
  void dispose() {
    _timer?.cancel();
    super.dispose();
  }
}

/// What was typed in all steps of a project. `what` is `code` or `story`.
class Edits {
  Edits(this._server, this.what);

  final Server _server;
  final String what;
  final _all = <String, Edit>{};

  Edit of(String step) => _all[step] ??= Edit(({required text, required before, other}) => what == 'code'
      ? _server.saveCode(step, text: text, before: before, other: other)
      : _server.saveStory(step, text: text, before: before, other: other));

  /// The step has another name now, or it is gone.
  void forget(String step) => _all.remove(step)?.dispose();

  /// Whether something is not saved yet, so that the window should not close.
  bool get isUnsaved => _all.values.any((edit) => edit.isUnsaved);

  /// Saves everything. Gives the steps for which that is not possible now.
  Future<List<String>> flush() async {
    final done = await Future.wait([for (final MapEntry(:key, :value) in _all.entries) value.flush().then((isDone) => isDone ? null : key)]);
    return done.nonNulls.toList();
  }

  /// The steps whose file has something else now, so that the user has to decide.
  Map<String, Edit> undecided() => {for (final MapEntry(:key, :value) in _all.entries) if (value.standing.is_ == 'changed') key: value};

  void dispose() => _all.keys.toList().forEach(forget);
}

/// More than this is not compared line by line, only from both ends.
const _most = 4000000;

/// Which lines of each text the other one does not have, counted from 0.
({Set<int> one, Set<int> two}) differingLines(String one, String two) {
  final a = one.split('\n'), b = two.split('\n'), onlyA = <int>{}, onlyB = <int>{};
  var start = 0, endA = a.length, endB = b.length;
  while (start < endA && start < endB && a[start] == b[start]) {
    start++;
  }
  while (endA > start && endB > start && a[endA - 1] == b[endB - 1]) {
    endA--;
    endB--;
  }
  final rows = endA - start, columns = endB - start, canCompare = rows * columns <= _most;
  // How many lines are the same from here to the end, for each pair of places.
  final same = Uint32List(canCompare ? (rows + 1) * (columns + 1) : 0);
  int at(int i, int j) => i * (columns + 1) + j;
  if (canCompare) {
    for (var i = rows - 1; i >= 0; i--) {
      for (var j = columns - 1; j >= 0; j--) {
        same[at(i, j)] = a[start + i] == b[start + j] ? same[at(i + 1, j + 1)] + 1 : max(same[at(i + 1, j)], same[at(i, j + 1)]);
      }
    }
  }
  var i = 0, j = 0;
  while (i < rows || j < columns) {
    if (canCompare && i < rows && j < columns && a[start + i] == b[start + j]) {
      i++;
      j++;
    } else if (j >= columns || (i < rows && (!canCompare || same[at(i + 1, j)] >= same[at(i, j + 1)]))) {
      onlyA.add(start + i++);
    } else {
      onlyB.add(start + j++);
    }
  }
  return (one: onlyA, two: onlyB);
}
