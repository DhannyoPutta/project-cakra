// Looking closer: which result fills the middle instead of the cards, and with which lens.

import 'dart:async';

import '../core/door.dart';
import '../core/server.dart';
import '../core/teller.dart';
import '../core/things.dart';
import '../panel/areas.dart' show Arrangement;
import '../panel/arranging.dart';
import '../state.dart';
import 'areas.dart';
import 'lens.dart';
import 'lenses.dart';
import 'table_lens.dart';
import 'wall/wall_lens.dart';

/// The first result of a step that can be looked at, or the one with this name.
Result? lookable(Step step, [String? result]) => step.results.where((one) {
  final isIt = result == null || one.name == result;
  return isIt && (one.isThere || one.isOld) && one.type != 'value' && one.type != 'choice';
}).firstOrNull;

class Closer extends Teller {
  Closer(this._server);

  /// Of the project as it shows, which can be an earlier run.
  final Server Function() _server;

  /// Where the sides stand, for as long as the project is open.
  Arranging arrangingWith({required bool hasTerminal}) =>
      _arranging ??= Arranging.passing(Arrangement.of(lookingAreas(hasTerminal: hasTerminal), isHidden: false));
  Arranging? _arranging;

  ({Step step, Result result})? _of;

  /// What somebody looks at. Nothing while the cards show.
  String? get step => _of?.step.name;
  bool get isOpen => _of != null;

  /// All files of the result, and the one of them that fills the stage by itself.
  WallLens? _wall;
  bool get hasWall => _wall != null;
  Lens? _lens;

  /// What fills the stage. Nothing until it is there.
  Lens? get lens => _lens ?? _wall;

  /// What the file on the stage is, and what it is called. Nothing for the wall and for a table.
  OneThing? get thing => _thing;
  OneThing? _thing;

  String? get trouble => _trouble;
  String? _trouble;
  Signal _signal = Signal();
  String? _version;

  /// A file whose format is broken, or is one that nothing here knows. Its bytes can still show.
  bool get hasBytes => _trouble != null && _broken != null;
  ({String? name})? _broken;
  Future<void> showBytes() async => await show(_broken!.name, readAs: 'bytes');

  static String _versionOf(Step step, Result result) => '${step.standing.ranAt} ${result.name} ${result.type} ${result.isThere}';

  /// The folders with the files that the table on the stage names, and whether it shows as these.
  List<Named> get named => _named;
  List<Named> _named = const [];
  Named? get ofNamed => _ofNamed;
  Named? _ofNamed;

  /// A table as its rows, or as the files that it names.
  Future<void> showNamed(Named? named) async {
    if (named == _ofNamed || _of == null) return;
    final (:step, :result) = _of!;
    final all = _named, picked = named == null ? null : _wall?.name;
    _drop();
    _named = all;
    _ofNamed = named;
    if (named == null) {
      _lens = TableLens(_server(), step.name, result.name);
      return tell();
    }
    tell();
    await _load(picked);
  }

  Future<void> _findNamed() async {
    final signal = _signal;
    try {
      final all = await _server().namedBy(_of!.step.name, _name, signal: signal);
      if (signal.isOver || isGone || all.isEmpty) return;
      _named = all;
      tell();
    } on Object catch (_) {
      // Then it is a table like any other.
    }
  }

  /// Shows a result. What is picked stays picked if there is a file with the same name.
  Future<void> open(Step step, {String? result, String? name}) async {
    final it = lookable(step, result);
    if (it == null) return;
    final picked = name ?? lens?.name ?? _thing?.thing.name;
    _drop();
    _of = (step: step, result: it);
    _version = _versionOf(step, it);
    if (it.shows == 'rows') {
      _lens = TableLens(_server(), step.name, it.name);
      tell();
      return await _findNamed();
    }
    tell();
    await _load(picked, isOpened: name != null);
  }

  /// A result has a name in the calls only if the step says one.
  String? get _name => _of!.step.kind == 'data' ? null : _of!.result.name;

  /// The step and the result with the files.
  ({String step, String? result}) get _from => _ofNamed == null ? (step: _of!.step.name, result: _name) : (step: _ofNamed!.step, result: _ofNamed!.result);

  Future<void> _load(String? picked, {bool isOpened = false, WallLens? before}) async {
    final signal = _signal, server = _server();
    final (:step, :result) = _from;
    try {
      final things = await server.things(step, result, signal: signal);
      if (signal.isOver || isGone) return;
      if (things.isAlone) return await _show(null);
      _wall?.dispose();
      _wall = WallLens(
        server: server, step: step, result: result, things: things, onOpen: (name) => unawaited(show(name)), picked: picked, before: before,
        // Data has no name for its result, but here it is a table like any other.
        ofTable: _ofNamed == null ? null : (step: _of!.step.name, result: _of!.result.name),
      );
      if (isOpened && picked != null && things.names.contains(picked)) return await _show(picked);
      tell();
    } on Object catch (error) {
      _fail(signal, error);
    }
  }

  void _fail(Signal signal, Object error) {
    if (signal.isOver || isGone) return;
    _trouble = wordsOf(error);
    tell();
  }

  /// One file by itself, read as what it is or as what somebody chose.
  Future<void> show(String? name, {String? readAs}) async {
    final signal = _signal;
    try {
      await _show(name, readAs: readAs);
    } on Object catch (error) {
      _fail(signal, error);
    }
  }

  Future<void> _show(String? name, {String? readAs}) async {
    final signal = _signal, server = _server();
    final (:step, :result) = _from;
    final ThingOf thing = (step: step, result: result, name: name, readAs: readAs);
    _broken = (name: name);
    final about = await server.aboutThing(thing, signal: signal);
    if (signal.isOver || isGone) return;
    _trouble = _broken = null;
    _lens?.dispose();
    _lens = lensOf(_thing = OneThing(server, thing, about));
    tell();
  }

  /// From one file to the wall, and from there to the cards.
  void back() {
    if (_thing == null || _wall == null) return close();
    _lens?.dispose();
    _lens = _thing = _trouble = _broken = null;
    tell();
  }

  void close() {
    if (!isOpen) return;
    _drop();
    _of = _version = null;
    tell();
  }

  /// The project as it is now, and the step that everything else is about. After another run of the
  /// step, its files are read again.
  void follow(Step? step) {
    if (!isOpen) return;
    if (step == null) return close();
    final isSame = step.name == _of!.step.name, it = lookable(step, isSame ? _of!.result.name : null);
    if (it == null) return isSame ? null : close();
    if (!isSame) return unawaited(open(step));
    final version = _versionOf(step, it);
    _of = (step: step, result: it);
    if (version == _version || !it.isThere) return;
    _version = version;
    if (it.shows == 'rows' && _ofNamed == null) return;
    _signal.abort();
    _signal = Signal();
    final opened = _thing?.thing.name;
    if (_wall == null) return unawaited(_load(null));
    unawaited(_load(opened ?? _wall!.name, isOpened: opened != null, before: _wall));
  }

  void _drop() {
    _signal.abort();
    _signal = Signal();
    _lens?.dispose();
    _wall?.dispose();
    _lens = _wall = _thing = _trouble = _broken = _ofNamed = null;
    _named = const [];
  }

  @override
  void dispose() {
    _drop();
    _arranging?.dispose();
    super.dispose();
  }
}
