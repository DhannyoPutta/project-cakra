// State that several widgets share, such as what runs. It asks the core and tells its widgets.

import 'package:flutter/foundation.dart';

import 'door.dart';

/// Tells whoever listens about each change, and nobody any more once it is gone.
///
/// What the core says comes in from outside, for example with `state =`. Do that when the news
/// comes, and not while widgets are built.
abstract class Teller extends ChangeNotifier {
  bool _isGone = false, _isSending = false;

  /// An answer can come after that.
  bool get isGone => _isGone;

  /// Whether something that somebody clicked is still on its way.
  bool get isSending => _isSending;

  @protected
  void tell() => _isGone ? null : notifyListeners();

  /// Does one thing at a time, and gives what went wrong to `fail`.
  @protected
  Future<void> act(Future<void> Function() work, void Function(String why) fail) async {
    if (_isSending) return;
    _isSending = true;
    tell();
    try {
      await work();
    } on Object catch (error) {
      if (!_isGone) fail(wordsOf(error));
    } finally {
      _isSending = false;
      tell();
    }
  }

  @override
  void dispose() {
    _isGone = true;
    super.dispose();
  }
}

/// Shows a sentence for a moment.
typedef Say = void Function(String said);
