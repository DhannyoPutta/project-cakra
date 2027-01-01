// Making a project, for the start screen and for the small window "New project": what is on its way, and what
// went wrong.

import '../core/launch.dart';
import '../core/teller.dart';
import '../system/system.dart';

/// Data of the user, with the button "Begin with a file".
const ofFile = 'a file';

/// What the small window makes.
const ofWindow = 'the window';

class Making extends Teller {
  Making(this._core, {required this.onMade, required this.isSeen, required this.say});

  final Core _core;

  /// It is a tab now.
  final void Function(Made made) onMade;

  /// Whether the screen shows that `what` began on, and with it `problem`. Else `say` says it.
  final bool Function(String what) isSeen;
  final Say say;

  /// What is on its way: `ofFile`, `ofWindow` or the name of an example.
  String? get what => isSending ? _what : null;
  String? _what;

  /// Why the last one did not work, and which one that was.
  ({String what, String why})? get problem => _problem;
  ({String what, String why})? _problem;

  Future<Place> place({String? name, String? data, String? around}) => _core.place(name: name, data: data, around: around);

  /// Lets the user choose a file, and makes a project around it at once. The project is called as the file.
  Future<void> beginWithFile() => _make(ofFile, () async {
    // Nothing is on its way while somebody still looks for it.
    _what = null;
    final file = await system.chooseData('Begin with a file');
    if (file == null) return null;
    _what = ofFile;
    tell();
    final (:name, :folder) = await _core.place(data: file);
    if (_isCancelled) return null;
    return await _core.make(name: name, folder: folder, data: file);
  });

  Future<void> example(String name) => _make(name, () => _core.example(name));

  /// Gives whether it is there now.
  Future<bool> make({required String name, required String folder, String? data}) => _make(ofWindow, () => _core.make(name: name, folder: folder, data: data));

  Future<bool> _make(String what, Future<Made?> Function() work) async {
    if (isSending) return false;
    _what = what;
    _problem = null;
    _isCancelled = false;
    var isThere = false;
    await act(() async {
      final made = await work();
      if (made == null || isGone) return;
      isThere = true;
      onMade(made);
    }, (why) => _isCancelled ? null : isSeen(what) ? _problem = (what: what, why: why) : say(why));
    return isThere;
  }

  /// Nobody wants any more what is on its way.
  void cancel() {
    if (!isSending) return;
    _isCancelled = true;
    _core.cancel();
  }

  bool _isCancelled = false;

  void forget() {
    _problem = null;
    tell();
  }
}
