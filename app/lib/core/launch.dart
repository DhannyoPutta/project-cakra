// Starts the core and waits until it says its address.

import 'dart:async';
import 'dart:convert';
import 'dart:io';

/// Next to the app when it is installed. While we work on it, `CAKRAWALA` names another one.
String program() {
  if (Platform.environment['CAKRAWALA'] case final named?) return named;
  final beside = File('${File(Platform.resolvedExecutable).parent.path}${Platform.pathSeparator}cakrawala${Platform.isWindows ? '.exe' : ''}');
  return beside.existsSync() ? beside.path : 'cakrawala';
}

class Core {
  Core._(this._process, this.address);

  final Process _process;

  /// With the key, so it is never shown.
  final String address;

  /// When it ends, for whatever reason.
  late final Future<int> end = _process.exitCode;

  static const _before = 'The board is at ';

  static Future<Core> start(List<String> folders) async {
    final process = await Process.start(program(), ['board', '--no-open', ...folders]);
    final address = Completer<String>(), said = StringBuffer();
    process.stdout.transform(utf8.decoder).transform(const LineSplitter()).listen((line) {
      final at = line.indexOf(_before);
      if (at >= 0 && !address.isCompleted) address.complete(line.substring(at + _before.length).trim());
    });
    process.stderr.transform(const Utf8Decoder(allowMalformed: true)).listen((text) => address.isCompleted ? stderr.write(text) : said.write(text));
    unawaited(process.exitCode.then((_) => address.isCompleted ? null : address.completeError(StateError(said.isEmpty ? 'Cakrawala did not start' : '$said'.trim()))));
    return Core._(process, await address.future);
  }

  /// On Linux and the Mac it ends what runs first. Windows ends it at once, with all that it started.
  Future<void> stop() async {
    _process.kill();
    await end.timeout(const Duration(seconds: 5), onTimeout: () {
      _process.kill(ProcessSignal.sigkill);
      return end;
    });
  }
}
