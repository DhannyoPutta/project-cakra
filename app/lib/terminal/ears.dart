// All terminals that show listen through one line, as the core offers it: `/terminal` of one
// project, with the one beside it.

import 'dart:async';
import 'dart:convert';

import '../core/door.dart';
import 'shell.dart';

/// The shell of the project with this tab, and how much of it was heard, as `Said.spot`.
typedef Wanted = ({int at, Json? spot});
typedef Heard = ({int at, Said said});

/// Opens a line that says what these shells say from there on, until the signal.
typedef Listen = Future<Stream<Heard>> Function(List<Wanted> all, Signal signal);

class _Ear {
  _Ear(this.at, this.spot);
  final int at;
  Json? spot;

  /// At once, so that it is known whether somebody is still busy with a piece.
  late final StreamController<Json> pieces = StreamController(sync: true, onResume: () {
    _free?.complete();
    _free = null;
  });
  Completer<void>? _free;

  /// The next piece waits until this one is done.
  Future<void> hear(Said said) async {
    if (pieces.isClosed) return;
    spot = said.spot;
    pieces.add(said.json);
    if (pieces.isPaused && !pieces.isClosed) await (_free ??= Completer()).future;
  }

  void end([Object? error]) {
    if (pieces.isClosed) return;
    if (error != null) pieces.addError(error);
    pieces.close();
    _free?.complete();
    _free = null;
  }
}

/// `Server(door, at, ears: Ears.of(door).hear)`, with one for the whole app.
class Ears {
  Ears(this._listen);

  /// At most two projects show. Another one is on its way out.
  factory Ears.of(Door door) => Ears((all, signal) async {
    final one = all.first, beside = all.elementAtOrNull(1);
    Json spotOf(String start, Json? spot) => {if (spot != null) ...{'${start}shell': spot['shell'], '${start}from': spot['from']}};
    final query = queryOf({...spotOf('', one.spot), if (beside != null) ...{'beside': beside.at, ...spotOf('beside_', beside.spot)}});
    final said = await door.line('/api/at/${one.at}/terminal$query', signal: signal);
    return said.map((event) => (at: event.name == 'said' ? one.at : beside!.at, said: Said(jsonDecode(event.data))));
  });

  final Listen _listen;
  var _all = <_Ear>[];
  Signal? _line;

  /// What the shell of this tab says, until the signal or until the line ends. Whoever listens
  /// decides whether to try again.
  Stream<Json> hear(int at, Json? spot, Signal signal) {
    final ear = _Ear(at, spot);
    void leave() {
      ear.end();
      if (_all.remove(ear)) unawaited(_open());
    }

    ear.pieces
      ..onListen = () {
        if (signal.isOver) return ear.end();
        unawaited(signal.over.then((_) => leave()));
        _all.add(ear);
        unawaited(_open());
      }
      ..onCancel = leave;
    return ear.pieces.stream;
  }

  /// A new line for those who listen now. It goes on where the old one was.
  Future<void> _open() async {
    final old = _line, line = _all.isEmpty ? null : Signal();
    _line = line;
    if (line == null) return old?.abort();
    try {
      final said = await _listen([for (final ear in _all) (at: ear.at, spot: ear.spot)], line);
      // Only now, because without anybody who listens, no program gets an answer.
      old?.abort();
      await for (final (:at, said: one) in said) {
        if (_line != line) return;
        await _all.where((ear) => ear.at == at).firstOrNull?.hear(one);
      }
      _end(line);
    } on Object catch (error) {
      old?.abort();
      _end(line, error);
    }
  }

  void _end(Signal line, [Object? error]) {
    if (_line != line) return;
    final all = _all;
    _all = [];
    _line = null;
    for (final ear in all) {
      ear.end(error);
    }
  }
}
