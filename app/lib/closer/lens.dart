// What shows while somebody looks closer at a result. Each shape of data is one `Lens`: it fills
// the middle, and the three places around it. `closer.dart` says which one it is.
//
// All of them keep to one rule. From far away one sees a summary of all of it, which leaves out
// nothing that stands out. Closer, one sees the thing itself. Only what shows is read and drawn.

import 'package:flutter/widgets.dart';

import '../core/door.dart';
import '../core/server.dart';
import '../core/teller.dart';
import '../core/things.dart';

abstract class Lens extends Teller {
  /// The data itself. It has the keyboard, and what it does not take goes to `onKey`.
  Widget stage(BuildContext context);

  /// On the left: what is in it, in groups. A click on one shows only that, or goes there.
  Widget groups(BuildContext context);

  /// Below: all of it as one strip, with a box around what shows. Mostly a `Ribbon`.
  Widget overview(BuildContext context);

  /// On the right: the one thing that somebody picked, and all that is known about it. It stays
  /// picked while somebody moves on.
  Widget picked(BuildContext context);

  /// Above the stage, at the right: the search, the order, and so on.
  List<Widget> tools(BuildContext context) => const [];

  /// How much there is, in a few words, such as `41,200 pictures`.
  String get words;

  /// The file that is picked, for the next step, which can have one with the same name.
  String? get name => null;

  /// A key that nobody typed into a field. Gives whether it did something.
  bool onKey(KeyEvent event) => false;
}

/// One file that a lens shows, and the way to ask for parts of it.
class OneThing {
  const OneThing(this.server, this.thing, this.about);
  final Server server;
  final ThingOf thing;
  final About about;

  /// What the user calls it.
  String get called => thing.name ?? thing.step;

  /// The answer has `asks` if it means to read a lot, and nobody said `knows` yet (`MayRead`).
  Future<Json> ask(Json ask, {bool knows = false, Signal? signal}) => server.partOf(thing, ask, knows: knows, signal: signal);
}

/// Asks for the newest thing only: what was asked before and did not come yet is dropped. For what
/// follows the pointer, such as moving along a line.
class Newest {
  Signal _signal = Signal();
  bool _isWorking = false, _isGone = false;
  Future<void> Function(Signal signal)? _next;

  bool get isBusy => _isWorking;

  /// While one is on its way, only the last of the others is asked for after it.
  Future<void> ask(Future<void> Function(Signal signal) work) async {
    _next = work;
    if (_isWorking) return;
    _isWorking = true;
    while (_next != null && !_isGone) {
      final work = _next!;
      _next = null;
      try {
        await work(_signal);
      } on Aborted {
        // Somebody wants something else by now.
      }
    }
    _isWorking = false;
  }

  /// Drops also what is on its way.
  void drop() {
    _next = null;
    _signal.abort();
    _signal = Signal();
  }

  void dispose() {
    _isGone = true;
    _next = null;
    _signal.abort();
  }
}
