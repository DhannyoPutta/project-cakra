// Which cards show their settings. The core remembers it on this computer and not in the project.

import 'package:flutter/foundation.dart';

import '../core/server.dart';

class Opened extends ChangeNotifier {
  Opened(this._server, List<String> first) : _names = Set.unmodifiable(first);
  final Server _server;

  /// Another set after each change.
  Set<String> get names => _names;
  Set<String> _names;

  /// One after the other, so that the last click counts.
  Future<void> _sent = Future.value();

  /// Opens a card, or folds it again.
  void turn(String name) => _put({..._names}..toggle(name));

  /// A step got another name, and its card stays as it was.
  void rename(String from, String to) {
    if (_names.contains(from)) _put({for (final name in _names) if (name != from) name, to});
  }

  void _put(Set<String> names) {
    _names = Set.unmodifiable(names);
    notifyListeners();
    _sent = _sent.then((_) => _send(names));
  }

  Future<void> _send(Set<String> names) async {
    try {
      await _server.post('/cards', {'open': [...names]});
    } on Object {
      // A card is folded the next time, and nothing is lost.
    }
  }
}

extension on Set<String> {
  void toggle(String name) => remove(name) ? null : add(name);
}
