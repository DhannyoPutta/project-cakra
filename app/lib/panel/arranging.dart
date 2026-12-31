// How the user has the areas, the same in all projects. It follows the pointer at once, and the
// core only keeps it for the next time.

import 'dart:async';
import 'dart:convert';

import '../core/door.dart';
import '../core/server.dart';
import '../core/teller.dart';
import 'areas.dart';

/// So long nothing more has to happen before it is kept.
const _quiet = Duration(milliseconds: 300);

class Arranging extends Teller {
  Arranging(this._door, Arrangement first)
      : _now = isUntouched(first) ? Arrangement.of(usual(), isHidden: false) : Arrangement.of(whole(first.areas), isHidden: first.isHidden);

  /// For something that is there only for a while, and nobody keeps where it stood.
  Arranging.passing(this._now) : _door = null;

  final Door? _door;
  Arrangement _now;
  Timer? _timer;

  /// A tab of the area that was opened last. In a narrow window, that one stays open.
  String? get last => _last;
  String? _last;

  /// All of them where they were at first, and open.
  void putBack() {
    _last = null;
    _change(Arrangement.of(usual(), isHidden: false));
  }

  /// All of them are folded for now, and come back as they were.
  bool get isHidden => _now.isHidden;
  Part get areas => _now.areas;

  /// The areas as they show.
  Part get shown => isHidden ? folding(areas, (_) => true) : areas;

  set areas(Part next) => _change(Arrangement.of(next, isHidden: isHidden));
  /// The areas after somebody moved this tab, which should be seen then.
  void place(Part next, String tab) {
    _last = tab;
    areas = next;
  }

  set isHidden(bool next) => next == isHidden ? null : _change(Arrangement.of(areas, isHidden: next));

  /// Folds the area of a tab, or opens it.
  void fold(String tab, {required bool isFolded}) => _fold((leaf) => leaf.tabs.contains(tab) ? isFolded : leaf.isFolded, last: isFolded ? null : tab);

  /// Somebody wants to see this tab.
  void show(String tab) => fold(tab, isFolded: false);

  /// Folds all that stands on one side of the cards, or opens it. `now` is what there is room for. Gives
  /// whether there is anything.
  bool turnSide(String side, Part now) {
    final there = tabsAt(now, side);
    if (there.isEmpty) return false;
    final isOpen = !tabsFolded(now).toSet().containsAll(there);
    _fold((leaf) => leaf.tabs.any(there.contains) ? isOpen : leaf.isFolded, last: isOpen ? null : there.first);
    return true;
  }

  /// Folds everything, or brings back what was open.
  void turnAll() => !isHidden && areas.isAllFolded ? _fold((_) => false) : isHidden = !isHidden;

  /// What was folded with all others stays so, except for what this is about.
  void _fold(bool Function(Part leaf) isFolded, {String? last}) {
    final next = folding(shown, isFolded), isSame = !isHidden && jsonEncode(next) == jsonEncode(areas);
    if (last != null) _last = last;
    isSame ? tell() : _change(Arrangement.of(next, isHidden: false));
  }

  void _change(Arrangement next) {
    _now = next;
    _timer?.cancel();
    if (_door != null) _timer = Timer(_quiet, _keep);
    tell();
  }

  void _keep() {
    _timer = null;
    // If that fails, the areas are somewhere else the next time, and nothing is lost.
    unawaited(keepArrangement(_door!, _now.json).then<void>((_) {}, onError: (_) {}));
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
