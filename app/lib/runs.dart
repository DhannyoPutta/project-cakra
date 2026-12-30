// What the user can start, stop and allow, and which question is open. Only the core decides
// whether something may run. This never says yes by itself.

import 'dart:async';

import 'core/door.dart';
import 'core/server.dart';
import 'core/teller.dart';
import 'state.dart';

/// What has to be answered or read before anything goes on.
sealed class Open {
  const Open();

  /// Another question has other buttons, also if they are at the same place.
  String get key;
}

class FirstOpen extends Open {
  const FirstOpen(this.question, this.changed);
  final FirstQuestion question;

  /// Whether it is another one than before: `open` while nobody had answered yet, or `answered`
  /// together with a yes that was for the one before.
  final String? changed;

  @override
  String get key => question.id;
}

class HeavyOpen extends Open {
  const HeavyOpen(this.asks);
  final Asks asks;

  @override
  String get key => asks.id;
}

class TroubleOpen extends Open {
  const TroubleOpen(this.text);
  final String text;

  @override
  String get key => 'trouble';
}

/// After so long, one wants to know what goes on and how to stop it.
const _long = Duration(seconds: 2);

class Runs extends Teller {
  Runs(this._server, this._state, {required this.save}) : _shown = _state.question {
    _watch();
  }

  final Server _server;

  /// Saves what is typed, and gives the steps for which that is not possible.
  final Future<List<String>> Function() save;

  Project _state;

  /// What waits for the first yes: a step and what it needs, or everything that is out of date.
  ({String? step})? _wanted;

  /// What is on the screen. A yes counts for this and for nothing newer.
  FirstQuestion? _shown;

  /// The question that was there before it, and the one whose yes did not count.
  String? _last, _refused;

  /// The question about heavy steps that somebody closed.
  String? _closed;
  String? _trouble, _said;
  Timer? _later;
  bool _isLong = false;

  /// One short sentence for next to the button.
  String? get said => _said;

  /// The run that one is told about. What runs by itself is over before anyone could read it.
  Run? get seen => _state.run != null && _state.run!.isLight && !_isLong ? null : _state.run;

  /// What stands below the button.
  String get words {
    if (_state.isRunningElsewhere) return 'A run is in progress in a terminal. Stop it there with Ctrl-C.';
    if (_said != null) return _said!;
    return switch (seen) {
      null => _state.lastRun?.words ?? '',
      Run(isLight: true) => 'Running light SQL.',
      Run(hasStarted: false) => 'Checking the data first.',
      _ => '',
    };
  }

  /// Whether those words need a line of their own. Where there is no room beside the button, only
  /// that a run went well can be left out.
  bool isLongAbout(Project state, {required bool isShort}) {
    if (words.isEmpty) return false;
    if (state.isRunningElsewhere || _said != null) return true;
    return words.length > 48 || (isShort && seen == null && !(state.lastRun?.isGood ?? true));
  }

  Open? get open {
    final Project(:question, :asks, :run) = _state;
    if (_trouble != null) return TroubleOpen(_trouble!);
    if (_wanted != null && question != null && _shown != null) {
      return FirstOpen(_shown!, _last == null ? null : _last == _refused ? 'answered' : 'open');
    }
    return asks != null && run == null && asks.id != _closed ? HeavyOpen(asks) : null;
  }

  /// What the core says now.
  set state(Project next) {
    // Somebody said yes in a terminal in the meantime. A question that was never there can still
    // be on its way.
    if (_state.question != null && next.question == null) _wanted = null;
    final wasRunning = _state.run != null;
    _state = next;
    if (wasRunning != (next.run != null)) _watch();
    _follow();
    tell();
  }

  void _watch() {
    _later?.cancel();
    _isLong = false;
    if (_state.run == null) return;
    _later = Timer(_long, () {
      _isLong = true;
      tell();
    });
  }

  /// Another question takes the place of the one that is open.
  void _follow() {
    final question = _state.question;
    if (_wanted == null || question == null || question.id == _shown?.id) return;
    // The first one that is shown is no other one.
    _last = _shown?.id;
    _shown = question;
  }

  Future<void> _send(Future<void> Function() work) {
    if (isSending) return Future.value();
    _trouble = _said = null;
    return act(work, (why) => _trouble = why);
  }

  void _ask(({String? step}) order) {
    _wanted = order;
    _shown = _state.question;
    _last = null;
    tell();
  }

  Future<void> _go(({String? step}) order, {Json? heavy}) async {
    // Or it would run what was there before the last keys.
    final unsaved = await save();
    if (unsaved.isNotEmpty) {
      _wanted = null;
      _trouble = 'The code of ${unsaved.first} is not saved yet, so nothing ran. Its Code tab says why.';
      return;
    }
    try {
      final began = await _server.post('/run', {'step': order.step, 'heavy': ?heavy}) as Json;
      _wanted = null;
      // The question comes with the state. It shows again, also if it was closed before.
      if (began['started'] != true) _closed = null;
    } on Refusal catch (no) {
      if (no.error == 'asks_first') {
        _ask(order);
      } else if (no.error != 'mistakes') {
        // Mistakes are listed already.
        rethrow;
      }
    }
  }

  /// Runs a step and what it needs, or without one everything that is out of date.
  Future<void> start([String? step]) async {
    if (_state.question == null) return _send(() => _go((step: step)));
    _trouble = _said = null;
    _ask((step: step));
  }

  Future<void> stop() async {
    try {
      await _server.post('/stop', const <String, Object>{});
    } on Object catch (error) {
      // It ended by itself just now.
      if (error case Refusal(error: 'no_run')) return;
      _trouble = 'Could not stop the run. It ends when you close Cakrawala.';
      tell();
    }
  }

  /// Whether this question is still the one that waits. A click can come after the next one is
  /// there and before it is drawn, and must not answer what nobody saw.
  Future<void> _answer(String key, Future<void> Function() work) => open?.key == key ? _send(work) : Future.value();

  /// The yes to the first question with this key. Then what was wanted runs.
  Future<void> allow(String key) => _answer(key, () async {
    final wanted = _wanted, shown = _shown;
    if (wanted == null || shown == null) return;
    try {
      await _server.post('/allow', {'id': shown.id});
    } on Refusal catch (no) {
      if (no.error != 'question_changed') rethrow;
      // The new one comes with the state, or is there already.
      _refused = shown.id;
      return;
    }
    await _go(wanted);
  });

  /// The answer to the question about heavy steps with this key: with them, or only the rest.
  Future<void> answer(String key, {required bool withThem}) => _answer(key, () async {
    if (_state.asks case final asks?) await _go((step: asks.step), heavy: {'id': asks.id, 'allow': withThem});
  });

  /// Whether light SQL runs by itself from now on.
  Future<void> turnLight(bool isOn) async {
    try {
      await _server.post('/light', {'on': isOn});
    } on Object catch (error) {
      _trouble = wordsOf(error);
      tell();
    }
  }

  /// Closes what is open. Nothing runs.
  void close() {
    // It may be starting right now.
    if (isSending) return;
    if (_trouble == null) _said = 'Nothing ran.';
    _trouble = _wanted = null;
    if (_state.asks case final asks?) {
      _closed = asks.id;
      // Or its tab would go on saying that it waits for an answer.
      unawaited(_server.post('/dismiss', {'id': asks.id}).then<void>((_) {}, onError: (_) {}));
    }
    tell();
  }

  @override
  void dispose() {
    _later?.cancel();
    super.dispose();
  }
}

/// What to say above a question that is another one now.
String changedWords(String changed) => changed == 'answered'
    ? 'The project changed just before your yes, so nothing ran. This is the new question.'
    : 'The project changed and now asks for something else.';

/// What each kind of word in a command means, as far as a question has it.
List<({String kind, String word, String means})> meaningsIn(FirstQuestion question) {
  final used = {for (final row in question.rows) if (row.isCommand) for (final word in row.words) word.is_};
  return [
    for (final one in const [
      (kind: 'command', word: 'command', means: 'what is started'),
      (kind: 'option', word: '--option', means: 'how it should work'),
      (kind: 'plain', word: 'parameter', means: 'what it works with'),
    ])
      if (used.contains(one.kind)) one,
  ];
}

/// What the buttons below something open say, and what each does: `allow`, `close`, `rest` or
/// `all`. The first one stands out. For heavy steps that is the careful one, as in the terminal.
List<({String words, String does, bool isMain})> answersTo(Open open) {
  switch (open) {
    case FirstOpen():
      return const [(words: 'Allow', does: 'allow', isMain: true), (words: 'Do not allow', does: 'close', isMain: false)];
    case HeavyOpen(:final asks):
      final steps = asks.steps, what = steps.length == 1 ? steps.single : 'them';
      return asks.hasRest
          ? [
              (words: 'Run only the rest', does: 'rest', isMain: true),
              (words: 'Run $what too', does: 'all', isMain: false),
              (words: 'Run nothing', does: 'close', isMain: false),
            ]
          : [(words: 'Run nothing', does: 'close', isMain: true), (words: 'Run $what', does: 'all', isMain: false)];
    case TroubleOpen():
      return const [(words: 'Close', does: 'close', isMain: false)];
  }
}
