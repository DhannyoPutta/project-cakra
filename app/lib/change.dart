// Changes what the project file says. The core does it and keeps everything else in the file as
// it is. If it would break something, it says why, and nothing is different.

import 'dart:async';

import 'core/door.dart';
import 'core/server.dart';
import 'core/teller.dart';

/// Where a wire begins. Of a choice, `result` is the answer.
typedef From = ({String step, String? result});

Json? _said(From? from) => from == null ? null : {'step': from.step, 'result': from.result};

/// One thing that somebody did (`crates/engine/src/edit/steps.rs`).
extension type Change(Json json) {
  /// `kind` is `sql`, `python` or `program`.
  Change.addStep({required String name, required String kind, From? from}) : this({'do': 'add_step', 'name': name, 'kind': kind, 'from': _said(from)});
  Change.addData({required String name, required String data}) : this({'do': 'add_data', 'name': name, 'data': data});
  Change.connect(String step, From from) : this({'do': 'connect', 'step': step, 'from': _said(from)});
  Change.disconnect(String step, {required String? input, required From from}) : this({'do': 'disconnect', 'step': step, 'input': input, 'from': _said(from)});

  /// Another name for an input, or another source.
  Change.input(String step, {required String input, required String name, required From from})
    : this({'do': 'input', 'step': step, 'input': input, 'name': name, 'from': _said(from)});
  Change.rename(String step, String name) : this({'do': 'rename', 'step': step, 'name': name});
  Change.delete(String step) : this({'do': 'delete', 'step': step});

  /// Another name or type for a result, or without `result`, a new one.
  Change.give(String step, {required String? result, required String name, required String kind})
    : this({'do': 'give', 'step': step, 'result': result, 'name': name, 'kind': kind});
  Change.giveNot(String step, String result) : this({'do': 'give_not', 'step': step, 'result': result});
  Change.set(String step, {required String? setting, required String name, required String? value})
    : this({'do': 'set', 'step': step, 'setting': setting, 'name': name, 'value': value});
  Change.unset(String step, String setting) : this({'do': 'unset', 'step': step, 'setting': setting});

  /// Without a value, it is what the code says.
  Change.turn(String step, String name, String? value) : this({'do': 'turn', 'step': step, 'name': name, 'value': value});

  /// `what` is `network` or `gpu`.
  Change.may(String step, String what, {required bool isOn}) : this({'do': 'may', 'step': step, 'what': what, 'is_on': isOn});
  Change.locate(String step, String data) : this({'do': 'locate', 'step': step, 'data': data});

  String get does => json['do'];

  /// The step that it is about, or the new one.
  String get step => json['step'] ?? json['name'];
  String? get name => json['name'];
  From? get from => switch (json['from']) {
    {'step': final String step, 'result': final String? result} => (step: step, result: result),
    _ => null,
  };
}

/// Sends the changes one after the other, so that each is about what the one before left.
class Changes extends Teller {
  Changes(this._server, {required this.save, required this.forget, required this.onGone});

  final Server _server;

  /// Saves what somebody typed about a step. Gives why that is not possible, or nothing.
  final Future<String?> Function(String step) save;

  /// Nobody types about a step with this name any more.
  final void Function(String step) forget;

  /// Hears of each delete, with the number that takes it back.
  final void Function(Change change, int id) onGone;

  /// How the last one went: `saved`, `saving` or `refused`.
  String get standing => _standing;
  String _standing = 'saved';

  Future<String?> _last = Future.value();
  int _waiting = 0;

  Future<String?> _next(Future<String?> Function() work) async {
    Future<String?> after(Future<void> before) async {
      await before;
      try {
        return await work();
      } on Object catch (error) {
        return wordsOf(error);
      }
    }

    _waiting += 1;
    _standing = 'saving';
    tell();
    final why = await (_last = after(_last));
    _waiting -= 1;
    if (_waiting == 0) _standing = why == null ? 'saved' : 'refused';
    tell();
    return why;
  }

  /// `place` is for the card of a new step. Gives why nothing was changed, or nothing if it was.
  Future<String?> send(Change change, [Json? place]) => _next(() async {
    // What is typed belongs to the step that has the name now.
    final isGone = change.does == 'rename' || change.does == 'delete';
    final why = isGone ? await save(change.step) : null;
    if (why != null) return why;
    final id = await _server.change(change.json, place);
    if (isGone) forget(change.step);
    if (id != null && !this.isGone) onGone(change, id);
    return null;
  });

  /// Brings back what the last delete took away. Gives why that is not possible, or nothing. If it
  /// is not over, it can work the next time.
  Future<({String why, bool isOver})?> undo(int id) async {
    var isOver = false;
    final why = await _next(() async {
      try {
        await _server.undo(id);
      } on Refusal catch (no) {
        isOver = const {'over', 'stranger'}.contains(no.error);
        rethrow;
      }
      return null;
    });
    return why == null ? null : (why: why, isOver: isOver);
  }

  /// When all that is on its way is done. Gives why something of it was refused, or nothing.
  Future<String?> settled() async {
    String? refused;
    while (_waiting > 0) {
      refused = await _last ?? refused;
    }
    return refused;
  }
}
