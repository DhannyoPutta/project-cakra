// What somebody can do with the tries of a project, and which question about one is open.
// Only the core decides whether something may run. This never says yes by itself.

import 'dart:async';

import '../core/door.dart';
import '../core/server.dart';
import '../core/teller.dart';
import '../state.dart';
import 'tries.dart';

/// What has to be answered before a try runs: the question about what is not trusted yet, or the
/// one about heavy work. `hasChanged` is whether the first one is another one than the user said yes to.
typedef Asked = ({FirstQuestion? question, bool hasChanged, Asks? asks});

class Trying extends Teller {
  Trying(this._server, this._tries, {required this.say});

  final Server _server;
  final Say say;
  List<Try> _tries;
  final _all = <int, Typed>{};
  int? _newest;

  /// What somebody clicked for. `answered` is the question that has its answer.
  ({int id, String? answered, bool hasChanged})? _wanted;

  List<Try> get tries => _tries;

  /// What the core says now.
  set tries(List<Try> next) {
    _tries = next;
    // One that was deleted somewhere else has nothing to save any more.
    _all.keys.where((id) => !next.any((one) => one.id == id)).toList().forEach(_forget);
    tell();
  }

  /// The one that was made here just now.
  int? get newest => _newest;

  /// It has the cursor now, and gets it only once.
  void met() => _newest = null;

  /// What is typed in it.
  Typed of(Try one) => _all[one.id] ??= Typed(one, (language, text) async {
    final said = await _server.post('/tries/${one.id}', {'language': language, 'text': text}) as Json;
    return said['edit'];
  });

  /// Whether something is not saved yet, so that the window should not close.
  bool get isUnsaved => _all.values.any((typed) => typed.isUnsaved);

  Asked? get open {
    final wanted = _wanted, one = _tries.where((one) => one.id == wanted?.id).firstOrNull;
    if (wanted == null || one == null || one.isRunning || of(one).isUnsaved) return null;
    final question = one.question, asks = one.asks;
    if (question != null && question.id != wanted.answered) return (question: question, hasChanged: wanted.hasChanged, asks: null);
    return asks != null && asks.id != wanted.answered ? (question: null, hasChanged: false, asks: asks) : null;
  }

  void _want(int id, {String? answered, bool hasChanged = false}) {
    _wanted = (id: id, answered: answered, hasChanged: hasChanged);
    tell();
  }

  void _forget(int id) => _all.remove(id)?.dispose();

  Future<void> _go(int id, [String? allow]) async {
    final typed = _all[id];
    // Or it would run what was there before the last keys.
    if (typed != null && !await typed.flush()) throw Refusal('trouble', typed.trouble!);
    try {
      await _server.post('/tries/$id/run', {'allow': allow});
    } on Object {
      // The answer to a question would start nothing now.
      _wanted = null;
      rethrow;
    }
  }

  /// The yes to the first question with this id. Then the try runs. If another one took its place
  /// before it was drawn, this does nothing.
  Future<void> allow(String id) => act(() async {
    final wanted = _wanted, question = open?.question;
    if (wanted == null || question?.id != id) return;
    try {
      await _server.post('/tries/${wanted.id}/allow', {'id': id});
    } on Refusal catch (no) {
      if (no.error != 'question_changed') rethrow;
      // The new one comes with the state.
      return _want(wanted.id, answered: id, hasChanged: true);
    }
    _want(wanted.id, answered: id, hasChanged: wanted.hasChanged);
    await _go(wanted.id);
  }, say);

  /// The answer to the question about heavy work with this id, in the same way.
  Future<void> answer(String id, {required bool withIt}) async {
    final wanted = _wanted, asks = open?.asks;
    if (wanted == null || asks?.id != id) return;
    if (!withIt) return _drop();
    _want(wanted.id, answered: id, hasChanged: wanted.hasChanged);
    await act(() => _go(wanted.id, id), say);
  }

  /// Closes what is open. Nothing runs.
  void close() => isSending ? null : _drop();

  void _drop() {
    _wanted = null;
    tell();
  }

  /// A new one in this language: `sql` or `python`.
  Future<void> add(String language) => act(() async => _newest = (await _server.post('/tries', {'language': language}) as Json)['id'], say);

  Future<void> run(int id) => act(() async {
    _want(id);
    await _go(id);
  }, say);

  /// Its text is another one now, so what was asked is not the question any more.
  void forgetWish(int id) => _wanted?.id == id ? _drop() : null;

  Future<void> stop(int id) => act(() => _server.post('/tries/$id/stop', const <String, Object>{}), say);

  Future<void> remove(int id) => act(() async {
    await _server.post('/tries/$id/delete', const <String, Object>{});
    _forget(id);
  }, say);

  /// Gives why there is no step, or nothing if there is one.
  Future<String?> makeStep(int id, String name) async {
    final typed = _all[id];
    if (typed != null && !await typed.flush()) return typed.trouble;
    try {
      await _server.post('/tries/$id/step', {'name': name});
      _forget(id);
      return null;
    } on Object catch (error) {
      return wordsOf(error);
    }
  }

  /// Saves all of them. Gives why that is not possible, or nothing.
  Future<String?> flush() async {
    final done = await Future.wait([for (final MapEntry(:key, :value) in _all.entries) if (value.isUnsaved) value.flush().then((isDone) => isDone ? null : key)]);
    final id = done.nonNulls.firstOrNull;
    return id == null ? null : 'Try $id is not saved yet. The Scratchpad tab says why.';
  }

  @override
  void dispose() {
    _all.keys.toList().forEach(_forget);
    super.dispose();
  }
}
