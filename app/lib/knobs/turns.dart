// Values that somebody chose on a card or in the Setup tab. They show at once, and the project
// file has them a moment later. Whoever clicks an arrow ten times wants the last value, so only
// one is on its way at a time.

import 'package:flutter/foundation.dart';

import '../state.dart' show Knob, Step;
import 'knobs.dart';

typedef _Key = ({String step, String name});

class _Wanted {
  _Wanted(this.value);
  final String? value;

  /// `new`, `sent` or `done`.
  String standing = 'new';

  /// How often the project had been looked at when the file had it.
  int looks = 0;
}

/// A look can begin before the file has the value and end after that. The one after it knows.
const _looksLater = 2;

/// Leaving a field with a click on Run sends its value first, and the answer can be there before
/// the click is. So a refusal still counts for a moment.
const _justNow = Duration(milliseconds: 1500);

class Turns extends ChangeNotifier {
  Turns({required this.send, required this.say});

  /// Writes a value into the project file. Gives why that was refused, or nothing.
  final Future<String?> Function(String step, String name, String? value) send;

  /// Tells why one was refused.
  final void Function(String why) say;

  final _wanted = <_Key, _Wanted>{};

  /// The last ones that the project file took and the project does not say yet.
  final _taken = <_Key, _Wanted>{};
  final _busy = <_Key, Future<void>>{};
  final _clock = Stopwatch()..start();
  ({String why, Duration at})? _refusal;
  int _looks = 0;
  bool _isGone = false;

  void turn(String step, String name, String? value) {
    final key = (step: step, name: name);
    _wanted[key] = _Wanted(value);
    if (!_busy.containsKey(key)) _busy[key] = _push(key);
    notifyListeners();
  }

  Future<void> _push(_Key key) async {
    for (var one = _wanted[key]; one != null && one.standing == 'new'; one = _wanted[key]) {
      one.standing = 'sent';
      final why = await send(key.step, key.name, one.value);
      if (why == null) {
        one
          ..standing = 'done'
          ..looks = _looks;
        _taken[key] = one;
        continue;
      }
      _refusal = (why: why, at: _clock.elapsed);
      if (_wanted[key] != one) continue;
      final last = _taken[key];
      last == null ? _wanted.remove(key) : _wanted[key] = last;
      _tell();
      if (!_isGone) say(why);
    }
    _busy.remove(key);
  }

  /// What the core says, and how often the project was looked at.
  void show(List<Step> steps, int looks) {
    _looks = looks;
    var isLess = false;
    for (final Step(name: step, :setup) in steps) {
      for (final knob in _taken.isEmpty ? const <Knob>[] : setup.knobs) {
        final key = (step: step, name: knob.name), one = _taken[key];
        if (one == null) continue;
        // The project says it now, so it can say something else later.
        final isThere = isSame(knob.takes, withValue(knob, one.value).value, knob.value);
        if (!isThere && looks < one.looks + _looksLater) continue;
        _taken.remove(key);
        if (_wanted[key] != one) continue;
        _wanted.remove(key);
        isLess = true;
      }
    }
    if (isLess) _tell();
  }

  /// The same steps with the values as they will be.
  List<Step> apply(List<Step> steps) => _wanted.isEmpty ? steps : [for (final step in steps) _withWanted(step)];

  Step _withWanted(Step step) {
    if (!_wanted.keys.any((key) => key.step == step.name)) return step;
    final knobs = [
      for (final knob in step.setup.knobs)
        switch (_wanted[(step: step.name, name: knob.name)]) { final one? => withValue(knob, one.value), _ => knob },
    ];
    return Step({...step.json, 'setup': {...step.setup.json, 'knobs': knobs}});
  }

  /// When the project file has all of them. Gives why one was refused just now, or nothing.
  Future<String?> settled() async {
    while (_busy.isNotEmpty) {
      await Future.wait([..._busy.values]);
    }
    final refusal = _refusal;
    return refusal != null && _clock.elapsed - refusal.at < _justNow ? refusal.why : null;
  }

  void _tell() => _isGone ? null : notifyListeners();

  @override
  void dispose() {
    _isGone = true;
    super.dispose();
  }
}
