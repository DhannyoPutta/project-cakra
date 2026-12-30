// The tries of the scratchpad: what is typed in one, until the core has it, and what to say
// about it. Knows nothing of widgets.

import 'dart:async';

import '../core/door.dart';
import '../core/teller.dart';
import '../names.dart';
import '../state.dart';
import '../views/views.dart' show WrongLine;

/// What came out of the last run (`crates/cli/src/board/tries.rs`).
extension type Ran(Json json) {
  int get id => json['id'];

  /// Whether a run now would be the same one.
  bool get isCurrent => json['is_current'];
  double get seconds => (json['seconds'] as num).toDouble();
  bool get hasRows => json['has_rows'];

  /// Nothing if there is no table, or if nobody counted.
  int? get rows => json['rows'];
  int get pictures => json['pictures'];
  String? get text => json['text'];
  String get printed => json['printed'];
  WrongLine? get mistake => maybe(json['mistake'], WrongLine.new);
}

extension type Try(Json json) {
  int get id => json['id'];

  /// `sql` or `python`.
  String get language => json['language'];
  String get text => json['text'];

  /// Goes up with each change of the text.
  int get edit => json['edit'];

  /// Whether what follows is about this text, and not about the one before.
  bool get isKnown => json['is_known'];
  List<String> get reads => (json['reads'] as List).cast();
  Weight? get weight => maybe(json['weight'], Weight.new);
  Unknown? get unknown => maybe(json['unknown'], Unknown.new);
  WrongLine? get mistake => maybe(json['mistake'], WrongLine.new);

  /// The step that has to run first.
  String? get needs => json['needs'];
  FirstQuestion? get question => maybe(json['question'], FirstQuestion.new);
  Asks? get asks => maybe(json['asks'], Asks.new);

  /// Whether it starts without a click, if light SQL does.
  bool get isLight => json['is_light'];

  /// Somebody started it.
  bool get isRunning => json['is_running'];

  /// For how long, also if nobody clicked.
  double? get seconds => (json['seconds'] as num?)?.toDouble();
  Ran? get ran => maybe(json['ran'], Ran.new);
}

/// So long nobody types before it is sent.
const _pause = Duration(milliseconds: 400);

/// What somebody types in one try. It stays while the panel shows something else.
class Typed extends Teller {
  Typed(Try one, this._save) : _text = one.text, _language = one.language, _edit = one.edit;

  /// Sends the text, and gives the number of the change.
  final Future<int> Function(String language, String text) _save;
  String _text, _language;

  /// Brings back the cursor and Ctrl-Z.
  Object? memory;

  /// What the core had last, from here or from another window.
  int _edit;
  String? _trouble;
  bool _isNew = false;
  Future<bool>? _sending;
  Timer? _timer;

  String get text => _text;
  String get language => _language;

  /// Why it is not saved.
  String? get trouble => _trouble;

  void type(String text) {
    if (text == _text) return;
    _text = text;
    _isNew = true;
    _timer?.cancel();
    _timer = Timer(_pause, flush);
    tell();
  }

  void speak(String language) {
    if (language == _language) return;
    _language = language;
    _isNew = true;
    flush();
  }

  @override
  bool get isSending => _sending != null;

  /// Whether the core does not have it yet.
  bool get isUnsaved => _isNew || isSending;

  /// Whether what the core says is about what stands here.
  bool isMeant(Try one) => !isUnsaved && one.edit >= _edit && one.isKnown;

  /// Takes what somebody typed in another window, unless something newer stands here. Says
  /// whether it did.
  bool meet(Try one) {
    if (isUnsaved || one.edit <= _edit) return false;
    _edit = one.edit;
    if (one.text == _text && one.language == _language) return false;
    _text = one.text;
    _language = one.language;
    tell();
    return true;
  }

  /// Sends what is new. Says whether the core has all of it.
  Future<bool> flush() {
    _timer?.cancel();
    return _sending ??= _send().whenComplete(() {
      _sending = null;
      tell();
    });
  }

  Future<bool> _send() async {
    // More can come while it is on its way.
    while (_isNew) {
      _isNew = false;
      try {
        _edit = await _save(_language, _text);
        _trouble = null;
      } on Object catch (error) {
        _isNew = true;
        _trouble = wordsOf(error);
        return false;
      }
    }
    return true;
  }

  @override
  void dispose() {
    _timer?.cancel();
    super.dispose();
  }
}

/// Whether only a click starts it. `isOn` is whether light SQL runs by itself.
bool needsClick(Try one, {required bool isOn}) {
  final isPython = one.language == 'python';
  if (one.text.trim().isEmpty || one.needs != null) return false;
  // It was found without a run, and a run would only say it again.
  if (!isPython && one.mistake != null && one.weight == null) return false;
  if (isPython || !isOn) return true;
  if (!one.isKnown) return false;
  // Light SQL that somebody stopped starts again with a click.
  final isDone = (one.ran?.isCurrent ?? false) || one.mistake != null;
  return !one.isLight || !(isDone || one.seconds != null);
}

/// How heavy it is. Nothing as long as nobody knows what is typed.
({String word, String tone, String rest})? weightOf(Try one) {
  final weight = one.weight;
  if (one.text.trim().isEmpty || one.needs != null) return null;
  if (weight != null) return (word: large(weight.words), tone: weight.grade, rest: ', ${weight.work} of work');
  // The mistake says why.
  if (one.mistake != null && one.language != 'python') return null;
  return one.isKnown || one.unknown != null ? (word: 'weight unknown', tone: 'note', rest: '') : null;
}

String readsOf(Try one) => one.reads.isEmpty ? '' : 'Reads ${listed(one.reads)}. ';

/// Below it: what it reads and what became of it. `isMeant` is whether that is about what
/// stands there now.
String footOfTry(Try one, {required bool isMeant}) {
  final ran = one.ran, reads = readsOf(one);
  if (one.text.trim().isEmpty) {
    return one.language == 'sql' ? 'Write SQL, and use any step by its name.' : 'Write Python. Every result is there under its name.';
  }
  if (one.needs != null) return 'Run ${coded(one.needs!)} first. It has no result yet.';
  if (ran == null) return one.mistake == null ? '${reads}Has not run yet.' : reads.trim();
  if (isMeant && !ran.isCurrent) return '${reads}This result is from before your last change.';
  if (ran.mistake != null) return '${reads}It stopped at the mistake.';
  return '$reads${ran.rows == null ? 'Not saved.' : '${count(ran.rows!, 'row')}, not saved.'}';
}

/// With its line, if the message does not have that.
String wrongWords(WrongLine wrong) =>
    wrong.line == null || wrong.message.startsWith('Line ') ? wrong.message : 'Line ${wrong.line}: ${wrong.message}';
