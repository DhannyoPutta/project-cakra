// Starts the core and waits until it says where it is (`docs/DOOR.md`).

import 'dart:async';
import 'dart:convert';
import 'dart:io';

import 'door.dart';

/// Next to the app. While we work on it, `CAKRAWALA` names another one, which has to be a whole path. A
/// bare name could be a file in the folder of a project.
String program() {
  if (Platform.environment['CAKRAWALA'] case final named? when File(named).isAbsolute) return named;
  final beside = File('${File(Platform.resolvedExecutable).parent.path}${Platform.pathSeparator}cakrawala${Platform.isWindows ? '.exe' : ''}');
  if (beside.existsSync()) return beside.path;
  throw const Refusal('no_core', 'The program cakrawala is not next to this app. Install Cakrawala again');
}

/// The door that this app knows.
const _known = 1;

/// Another core was running already and has the project now.
class Elsewhere implements Exception {
  const Elsewhere(this.words);
  final String words;

  @override
  String toString() => words;
}

/// What a new project would be called, and the folder that it would be in.
typedef Place = ({String name, String folder});

/// A project that is there now, as the tab `at`. `step` is its data, and `leftOut` says how many files of a folder
/// were not copied.
typedef Made = ({int at, String name, String folder, String? step, int leftOut});

class Core {
  Core._(this._process, this.door, Stream<String> lines) {
    lines.listen(_hear, onDone: _onEnd);
    // One that has ended does not listen any more. `end` says so.
    unawaited(_process.stdin.done.then((_) {}, onError: (_) {}));
  }

  final Process _process;
  final Door door;

  /// When it ends, for whatever reason.
  late final Future<int> end = _process.exitCode;

  final _asked = <int, Completer<Json>>{};
  int _count = 0;

  /// Changes these settings of the user, and gives all of them. Only we can do that, because it does not go through
  /// the door (`docs/DOOR.md`).
  // Programs in a terminal that is switched off get a moment to end.
  Future<Json> settings(Json changed) => _ask('settings', changed, within: const Duration(seconds: 15));

  /// Where a new project with this name or around this data would be. Makes nothing.
  Future<Place> place({String? name, String? data, String? around}) async {
    final said = await _ask('place', {'name': ?name, 'data': ?data, 'around': ?around}, within: const Duration(seconds: 15));
    return (name: said['name'] as String, folder: said['folder'] as String);
  }

  /// Makes a project and opens it. Much data takes a while to copy, and `cancel` ends that.
  Future<Made> make({required String name, required String folder, String? data}) {
    final said = _ask('new', {'name': name, 'folder': folder, 'data': ?data});
    _newest = _count;
    return said.then(_madeOf);
  }

  /// The project that `make` was asked for last does not get made, and what is there of it goes away.
  void cancel() {
    if (_asked.containsKey(_newest)) _process.stdin.writeln(jsonEncode({'id': ++_count, 'cancel': _newest}));
  }

  int _newest = 0;

  /// Opens a copy of an example.
  Future<Made> example(String name) async => _madeOf(await _ask('example', {'name': name}));

  static Made _madeOf(Json said) => (at: said['at'], name: said['name'], folder: said['folder'], step: said['step'], leftOut: said['left_out']);

  Future<Json> _ask(String what, Json about, {Duration? within}) async {
    if (_isOver) throw _gone;
    final id = ++_count, answer = _asked[id] = Completer<Json>();
    _process.stdin.writeln(jsonEncode({'id': id, what: about}));
    try {
      return await (within == null ? answer.future : answer.future.timeout(within));
    } on TimeoutException {
      throw _gone;
    } finally {
      _asked.remove(id);
    }
  }

  static const _gone = Refusal('trouble', 'Cakrawala does not answer. It may have ended; then start it again');

  void _hear(String line) {
    try {
      final said = jsonDecode(line) as Json, asked = _asked.remove(said['id']);
      if (said case {'settings': final Json it} || {'place': final Json it} || {'project': final Json it}) asked?.complete(it);
      if (said case {'problem': final String words}) asked?.completeError(Refusal('trouble', words));
    } on Object {
      // It says nothing else that we know.
    }
  }

  bool _isOver = false;

  void _onEnd() {
    _isOver = true;
    for (final asked in [..._asked.values]) {
      if (!asked.isCompleted) asked.completeError(_gone);
    }
  }

  /// Without a folder, no project is open yet. A second start brings its folder to the core that is
  /// there. Throws `Elsewhere` then, or a `Refusal` if it does not start.
  static Future<Core> start({String? folder, bool hasTerminal = false, String? from}) async {
    final Process process;
    try {
      process = await Process.start(from ?? program(), ['board', '--launcher', if (hasTerminal) '--terminal', ?folder]);
    } on ProcessException catch (error) {
      throw Refusal('no_core', 'Cakrawala could not be started: ${error.message}');
    }
    // Nobody reads it, but a full pipe would stop the core.
    unawaited(process.stderr.drain<void>());
    final lines = process.stdout.transform(utf8.decoder).transform(const LineSplitter()).asBroadcastStream();
    final line = await lines.firstWhere((_) => true, orElse: () => '');
    Json said = const {};
    try {
      said = jsonDecode(line) as Json;
    } on Object {
      // An older one does not know how to start for a launcher.
    }
    if (said case {'door': _known, 'address': final String address, 'key': final String key}) return Core._(process, Door('$address/#key=$key'), lines);
    lines.listen((_) {});
    if (said case {'opened': final String words}) throw Elsewhere(words);
    if (said case {'problem': final String words}) throw Refusal('no_start', words);
    process.kill();
    throw const Refusal('other_core', 'This app and the Cakrawala next to it do not fit together. Install both again');
  }

  /// Brings another folder to the core that is there. It opens as a tab.
  static Future<void> bring(String folder, {String? from}) async {
    try {
      final other = await start(folder: folder, from: from);
      // There was none any more.
      await other.stop();
    } on Elsewhere {
      return;
    }
    throw const Refusal('trouble', 'Cakrawala does not answer. It may have ended; then start it again.');
  }

  /// It first ends what runs.
  Future<void> stop() async {
    door.close();
    await _process.stdin.close();
    await end.timeout(const Duration(seconds: 5), onTimeout: () {
      _process.kill(ProcessSignal.sigkill);
      return end;
    });
  }
}
