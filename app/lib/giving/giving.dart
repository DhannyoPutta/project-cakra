// What leaves the app in one project: results and charts that somebody copies or saves. Saving goes on
// while they look at something else, and a sentence at the bottom says what came of it.

import 'dart:async';

import 'package:flutter/widgets.dart';

import '../core/door.dart';
import '../parts/toast.dart';
import '../state.dart' show large, sentence;
import '../system/system.dart';

/// What to say in the end. Nothing if there is nothing to say yet.
typedef Outcome = List<Word>?;

Word plain(String text) => (text: text, isName: false);

/// The bytes of a file, once somebody chose that it goes to `path`. Null if something has to be asked first.
typedef Bytes = Future<Stream<List<int>>?> Function(Signal signal, String path);

/// Something on its way to a file with this name.
typedef _Saving = ({Signal signal, String name, Completer<void> isDone});

class Giving extends ChangeNotifier {
  Giving(this._toasts);
  final Toasts _toasts;

  /// By what is saved. While the user chooses a place, there is nothing to stop yet.
  final _saving = <Object, _Saving>{};
  bool _isBusy = false, _isOver = false;

  bool isSaving(Object what) => _saving.containsKey(what);
  void stop(Object what) => _saving[what]?.signal.abort();

  /// One thing at a time: a second press comes too early.
  Future<void> _alone(Future<Outcome> Function() act) async {
    if (_isBusy) return;
    _isBusy = true;
    try {
      _say(await act());
    } on Object catch (error) {
      _say([plain(large(sentence(wordsOf(error))))]);
    } finally {
      _isBusy = false;
    }
  }

  void _say(Outcome words) => _isOver || words == null ? null : _toasts.sayOf(words);

  Future<void> copy(Future<Outcome> Function() act) => _alone(act);

  /// Asks where `name` goes. `what` tells it from others that are saved at the same time.
  Future<void> save(Object what, String name, Bytes bytes) => isSaving(what) ? Future.value() : _alone(() async {
    if (await system.chooseFile('Save', name: name) case final path?) unawaited(write(what, path, bytes));
    return null;
  });

  Future<void> write(Object what, String path, Bytes bytes) async {
    final (:signal, :name, :isDone) = _saving[what] = (signal: Signal(), name: path.split(RegExp(r'[\\/]')).last, isDone: Completer());
    notifyListeners();
    Outcome said;
    try {
      if (await bytes(signal, path) case final all?) {
        await system.writeFile(path, all);
        said = [plain('Saved as '), (text: name, isName: true), plain('.')];
      }
    } on Object catch (error) {
      said = [plain(signal.isOver ? 'Nothing was saved.' : large(sentence(wordsOf(error))))];
    }
    _saving.remove(what);
    isDone.complete();
    if (_isOver) return;
    notifyListeners();
    _say(said);
  }

  /// What the user knows that stops with the tab.
  Set<_Saving> _warned = const {};

  /// Says after `show` what is still being saved, and the second time stops it. Gives whether the tab can close.
  Future<bool> leave(void Function() show) async {
    final all = {..._saving.values};
    if (_warned.containsAll(all)) {
      [..._saving.keys].forEach(stop);
      // The beginning of a file is deleted.
      await Future.wait([for (final one in all) one.isDone.future]).timeout(const Duration(seconds: 2), onTimeout: () => const []);
      return true;
    }
    _warned = all;
    show();
    _toasts.sayOf([
      for (final (at, one) in all.indexed) ...[if (at > 0) plain(at == all.length - 1 ? ' and ' : ', '), (text: one.name, isName: true)],
      plain(' ${all.length == 1 ? 'is' : 'are'} still being saved. To close the tab and stop that, click × again.'),
    ]);
    return false;
  }

  @override
  void dispose() {
    _isOver = true;
    [..._saving.keys].forEach(stop);
    super.dispose();
  }

  /// That of the project around it, if one can copy and save there.
  static Giving? of(BuildContext context) => context.dependOnInheritedWidgetOfExactType<CanGive>()?.notifier;
}

/// Around everything of a project.
class CanGive extends InheritedNotifier<Giving> {
  const CanGive({super.key, required Giving giving, required super.child}) : super(notifier: giving);
}
