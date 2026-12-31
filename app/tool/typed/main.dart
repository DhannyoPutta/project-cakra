// One of the places where somebody types, and nothing else. What arrives there is the next line in `SAID`,
// so that `run.sh` can compare it with the keys that were pressed. `SLOW` is what each key costs, in milliseconds.
//
//   flutter build linux --release -t tool/typed/main.dart

import 'dart:async';
import 'dart:convert';
import 'dart:io';
import 'dart:ui' show AppExitResponse;

import 'package:cakrawala_app/canvas/new_card.dart' show NameField;
import 'package:cakrawala_app/editor/code_editor.dart';
import 'package:cakrawala_app/editor/controller.dart';
import 'package:cakrawala_app/frame.dart';
import 'package:cakrawala_app/parts/field.dart';
import 'package:cakrawala_app/story/editor.dart';
import 'package:cakrawala_app/system/larger.dart';
import 'package:cakrawala_app/xterm/xterm.dart';
import 'package:flutter/widgets.dart';

final _said = File(Platform.environment['SAID']!), _slow = int.parse(Platform.environment['SLOW'] ?? '0');

void _say(String what) => _said.writeAsStringSync('${jsonEncode(what)}\n', mode: FileMode.append, flush: true);

void main() async {
  Platform.environment['PLACE'] == 'silent' ? _Silent() : AppBinding();
  FocusManager.instance.addEarlyKeyEventHandler((_) {
    final since = Stopwatch()..start();
    while (since.elapsedMilliseconds < _slow) {}
    return KeyEventResult.ignored;
  });
  // As in the app, what is typed into comes after the first picture.
  runApp(const App(child: SizedBox()));
  await WidgetsBinding.instance.endOfFrame;
  runApp(App(child: switch (Platform.environment['PLACE']) {
    'terminal' => TerminalView(Terminal(onOutput: _say), autofocus: true),
    'code' => _Code(),
    'story' => const _Story(),
    'started' => const SizedBox(),
    final place => _Field(isName: place == 'name', saysAtEnd: place == 'closing' || place == 'silent'),
  }));
  // What a program hears that the app starts.
  if (Platform.environment['PLACE'] == 'started') _say(((await Process.run('env', const [])).stdout as String).split('\n').where((one) => one.contains('SYNC_MODE')).join(' '));
}

/// Never says that a key is done.
class _Silent extends AppBinding {
  @override
  Future<void> handleSystemMessage(Object message) => (message as Map)['type'] == 'typed' ? Completer<void>().future : super.handleSystemMessage(message);
}

class _Code extends StatelessWidget {
  _Code();
  final _code = CodeLineEditingController.fromText('');

  @override
  Widget build(BuildContext context) => CodeEditor(controller: _code, label: 'Code', autofocus: true, onSave: () => _say(_code.text), onRun: () => _say('run ${_code.text}'));
}

class _Field extends StatefulWidget {
  const _Field({required this.isName, required this.saysAtEnd});

  /// Makes other letters of some.
  final bool isName;

  /// Only once somebody closes the window.
  final bool saysAtEnd;

  @override
  State<_Field> createState() => _FieldState();
}

class _FieldState extends State<_Field> {
  String _value = '';

  void _onType(String text) => setState(() => _value = text);

  late final _closing = AppLifecycleListener(onExitRequested: () async {
    _say(_value);
    return AppExitResponse.exit;
  });

  @override
  void initState() {
    super.initState();
    if (widget.saysAtEnd) _closing;
  }

  @override
  Widget build(BuildContext context) => Align(child: widget.isName
      ? NameField(value: _value, onType: _onType, isFirst: true, onEnter: () => _say(_value))
      : TextField(words: 'Name', value: _value, onType: _onType, isFirst: true, width: 900, onEnter: () => _say(_value)));
}

class _Story extends StatefulWidget {
  const _Story();

  @override
  State<_Story> createState() => _StoryState();
}

class _StoryState extends State<_Story> {
  final _editor = GlobalKey<StoryEditorState>();
  String _text = '';

  @override
  void initState() {
    super.initState();
    WidgetsBinding.instance.addPostFrameCallback((_) => _editor.currentState!.goTo(0));
  }

  @override
  Widget build(BuildContext context) => SingleChildScrollView(child: StoryEditor(
    key: _editor, label: 'Story', text: _text, isValue: (_) => false, names: '', stand: (_, _, _, {required isBlock}) => const SizedBox(), standsFor: 0,
    spansOf: (_, _) => null, onInsets: (_) {}, onOpen: (_) {},
    writing: (onType: (text) => setState(() => _text = text), onSave: () => _say(_text), hint: '', onPaste: () async => false),
  ));
}
