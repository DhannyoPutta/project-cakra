// How the user has the areas, the same in all projects. It follows the pointer at once, and the
// core only keeps it for the next time.

import 'dart:async';

import '../core/door.dart';
import '../core/server.dart';
import '../core/teller.dart';
import 'areas.dart';

/// So long nothing more has to happen before it is kept.
const _quiet = Duration(milliseconds: 300);

class Arranging extends Teller {
  Arranging(this._door, Arrangement first) : _now = Arrangement.of(whole(first.areas), isHidden: first.isHidden);

  final Door _door;
  Arrangement _now;
  Timer? _timer;

  bool get isHidden => _now.isHidden;
  Part get areas => _now.areas;

  set areas(Part next) => _change(Arrangement.of(next, isHidden: isHidden));
  set isHidden(bool next) => next == isHidden ? null : _change(Arrangement.of(areas, isHidden: next));

  void _change(Arrangement next) {
    _now = next;
    _timer?.cancel();
    _timer = Timer(_quiet, _keep);
    tell();
  }

  void _keep() {
    _timer = null;
    // If that fails, the areas are somewhere else the next time, and nothing is lost.
    unawaited(keepArrangement(_door, _now.json).then<void>((_) {}, onError: (_) {}));
  }

  /// Does not wait for the pause, because the app closes.
  void keepNow() {
    if (!(_timer?.isActive ?? false)) return;
    _timer!.cancel();
    _keep();
  }

  @override
  void dispose() {
    keepNow();
    super.dispose();
  }
}
