// What somebody does with the earlier runs of a project: the list, the run that the board shows,
// the two that are compared, and the question before one comes back. It is here and not in the
// tab, so that nothing is lost when another tab is opened.

import '../core/door.dart';
import '../core/server.dart';
import '../core/teller.dart';
import 'history.dart';

/// How often it asks again while the values of old runs are still read.
const _times = 20;

class History extends Teller {
  History(this._server, {required this.say, required this.save});

  final Server _server;
  final Say say;

  /// Saves what was typed, and gives why that is not possible.
  final Future<String?> Function() save;

  PastList? _list;
  String? _problem;
  Then? _then;
  Pair? _pair;
  Back? _asked;

  /// Only the last click counts, however long the answers take.
  Signal? _looking;

  PastList? get list => _list;
  String? get problem => _problem;

  /// The project as it was in the run that the board shows, or nothing for now.
  Then? get then => _then;

  /// Where its results and its code are.
  Server get server => _there ?? _server;
  Server? _there;

  Pair? get pair => _pair;

  /// What would happen if the run came back, once somebody asked for that. The answer can come after
  /// somebody left the run, or while another one is shown.
  Back? get asked => _then != null && _asked?.run.id == _then!.past.id ? _asked : null;

  /// Gets the newest runs, also when one began.
  Future<void> refresh(Signal signal) async {
    for (var times = 0; times < _times; times++) {
      try {
        final next = PastList(await _server.get('/history', signal: signal) as Json);
        if (signal.isOver) return;
        _problem = null;
        _list = joined(_list, next);
        tell();
        if (next.isWhole) return;
      } on Object catch (error) {
        if (signal.isOver) return;
        _problem = wordsOf(error);
        return tell();
      }
    }
  }

  /// Older ones below.
  Future<void> more() => act(() async {
    final last = _list?.runs.lastOrNull;
    if (last == null) return;
    final next = PastList(await _server.get('/history', about: {'before': last.id}) as Json);
    if (_list case final old?) _list = longer(old, next);
  }, say);

  void _show(Then? next) {
    if (next?.past.id != _then?.past.id) _there = next == null ? null : _server.asOf(next.past.id);
    _then = next;
  }

  /// Shows the project as it was in this run.
  Future<void> look(int id) async {
    _looking?.abort();
    final signal = _looking = Signal();
    _asked = null;
    tell();
    try {
      final next = Then(await _server.get('/history/$id', signal: signal) as Json);
      if (signal.isOver) return;
      _show(next);
      if (_pair case final pair?) _pair = (one: id, other: pair.other);
      tell();
    } on Object catch (error) {
      if (!signal.isOver) say(wordsOf(error));
    }
  }

  /// Back to now.
  void leave() {
    _looking?.abort();
    _looking = null;
    _show(null);
    _asked = null;
    _pair = null;
    tell();
  }

  /// Without two, the list shows again.
  void compare(Pair? pair) {
    _pair = pair;
    tell();
  }

  /// Keeps a run for good, or not any more.
  Future<void> star(int id, bool isOn) => act(() async {
    final said = await _server.post('/history/$id/star', {'on': isOn}) as Json;
    _list = _list?.withStar(id, said['has_star'] as bool);
  }, say);

  /// How much room earlier results can take. Gives why it is not changed, or nothing if it is.
  Future<String?> limit(String limit) async {
    try {
      final room = await _server.post('/history/limit', {'limit': limit}) as Json;
      _list = _list?.withRoom(room);
      tell();
      return null;
    } on Object catch (error) {
      return wordsOf(error);
    }
  }

  /// Asks what would happen if the run that shows came back.
  Future<void> ask() => act(() async {
    final then = _then;
    if (then == null) return;
    final why = await save();
    if (why != null) return say(why.replaceFirst(RegExp(r'\.$'), ', after a click on Back to now.'));
    _asked = Back(await _server.get('/history/${then.past.id}/back') as Json);
  }, say);

  /// Closes that question.
  void close() {
    _asked = null;
    tell();
  }

  /// The project becomes as it was in the run. `id` is that of the question on the screen. If it
  /// is another one by now, this does nothing.
  Future<void> bringBack(String id) => act(() async {
    final asked = this.asked;
    if (asked?.id != id) return;
    final run = asked!.run;
    try {
      await _server.post('/history/${run.id}/back', {'id': asked.id});
    } on Object {
      // Whoever changed something in the meantime sees what it is about now.
      _asked = null;
      rethrow;
    }
    if (isGone) return;
    leave();
    say('The project is as it was at ${whenOf(run.at).whole}. What you had before is in the history.');
  }, say);

  @override
  void dispose() {
    _looking?.abort();
    super.dispose();
  }
}
