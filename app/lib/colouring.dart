// Which wires have a colour of their own. One shows at once, and the core is told afterwards. It
// keeps each in a small file of the project, beside the places of the cards.

import 'package:flutter/foundation.dart';

import 'canvas/cards.dart' show Wire;
import 'core/door.dart';
import 'core/server.dart';
import 'state.dart' show Project;

/// What a state says. The name of each colour is one of `Colours.wires`.
Map<Wire, String> coloursIn(Project state) => {
  for (final one in state.wireColours) (from: one['from'], result: one['result'], to: one['to'], input: one['input'], label: one['answer']): one['colour'],
};

class Colouring extends ChangeNotifier {
  Colouring(this._server, {required this.say});
  final Server _server;

  /// Why a colour could not be saved.
  final ValueChanged<String> say;

  /// What the core said last, and what is not known to be saved yet. Nothing for a wire as usual.
  Map<Wire, String> _theirs = const {};
  final _mine = <Wire, String?>{}, _waiting = <Wire, String?>{};
  bool _isSending = false, _isGone = false;

  /// As for the places: how often the core had changed something in the state that shows, and in the
  /// first one that has all of ours.
  int _placed = 0, _known = 0;

  Map<Wire, String> get colours => _colours;
  Map<Wire, String> _colours = const {};

  void show(Project state) {
    _theirs = coloursIn(state);
    _placed = state.placed;
    _settle();
  }

  /// Without a colour, the wire looks as usual again.
  void pick(Wire wire, String? colour) {
    _mine[wire] = _waiting[wire] = colour;
    _settle();
    _send();
  }

  Future<void> _send() async {
    if (_isSending) return;
    _isSending = true;
    while (_waiting.isNotEmpty) {
      final MapEntry(key: wire, value: colour) = _waiting.entries.first;
      _waiting.remove(wire);
      final said = {'from': wire.from, 'result': wire.result, 'to': wire.to, 'input': wire.input, 'answer': wire.label};
      try {
        _known = (await _server.post('/wires', {'wire': said, 'colour': colour}) as Json)['placed'];
      } on Object catch (error) {
        // Somebody can have picked another one since then.
        if (!_waiting.containsKey(wire)) _mine.remove(wire);
        if (!_isGone) say('The colour of the wire could not be saved: ${wordsOf(error)}');
      }
    }
    _isSending = false;
    _settle();
  }

  /// An older state can still be on its way. It would take the colour away for a moment.
  void _settle() {
    if (!_isSending && _waiting.isEmpty && _placed >= _known) _mine.clear();
    final next = {..._theirs, for (final MapEntry(:key, :value) in _mine.entries) key: ?value};
    _mine.forEach((wire, colour) => colour == null ? next.remove(wire) : null);
    if (_isGone || mapEquals(next, _colours)) return;
    _colours = next;
    notifyListeners();
  }

  @override
  void dispose() {
    _isGone = true;
    super.dispose();
  }
}
