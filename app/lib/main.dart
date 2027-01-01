import 'dart:async';
import 'dart:ui';

import 'package:flutter/foundation.dart';
import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';

import 'board.dart';
import 'core/door.dart';
import 'core/launch.dart';
import 'core/server.dart';
import 'frame.dart';
import 'look/theme.dart';
import 'look/wear.dart';
import 'panel/arranging.dart';
import 'parts/button.dart';
import 'parts/finding.dart';
import 'parts/message.dart';
import 'projects.dart';
import 'settings/settings.dart';
import 'settings/settings_window.dart';
import 'start/making.dart';
import 'start/new_project.dart';
import 'start/start_screen.dart';
import 'story/on_board.dart';
import 'system/aloud.dart';
import 'system/larger.dart';
import 'system/licences.dart';
import 'system/system.dart';
import 'tabs/look_menu.dart' show LookMenu;
import 'tabs/row.dart' show Wearing;
import 'tabs/window_row.dart' show WindowButton, WindowRow;
import 'terminal/ears.dart';
import 'viewer/viewer.dart';

/// `cakrawala-app [--terminal] [FOLDER]`
void main(List<String> words) {
  AppBinding();
  addLicences();
  // A part that breaks says so in its place, and the rest goes on.
  ErrorWidget.builder = (_) => const Broken();
  unawaited(clearOldPages());
  runApp(Main(folder: words.where((word) => !word.startsWith('--')).firstOrNull, hasTerminal: words.contains('--terminal')));
}

/// The app with its core: it starts one, shows what is there, and ends it with the window.
class Main extends StatefulWidget {
  const Main({super.key, this.folder, this.hasTerminal = false, this.start = Core.start});
  final String? folder;
  final bool hasTerminal;
  final Future<Core> Function({String? folder, bool hasTerminal, String? from}) start;

  @override
  State<Main> createState() => _MainState();
}

class _MainState extends State<Main> {
  late final _closing = AppLifecycleListener(onExitRequested: _onExit);
  final _projects = GlobalKey<ProjectsState>(), _leaving = <int, Leave>{}, _isTelling = Telling(), _aloud = Aloud();
  Core? _core;
  Following? _following;
  Wearing? _wearing;
  Ears? _ears;
  Arranging? _arranging;
  Choosing? _choosing;
  Making? _making;

  /// The page of the settings that shows, or nothing.
  String? _settings;

  /// The small window for a new project shows.
  bool _isNew = false;

  /// The data that a new project was made around, by its tab.
  final _begins = <int, String>{};
  Object? _problem;
  bool _isOver = false, _isLeaving = false;

  @override
  void initState() {
    super.initState();
    _closing;
    _aloud.begin();
    FocusManager.instance
      ..addLateKeyEventHandler(larger.onKey)
      ..addLateKeyEventHandler(_onKey);
    larger.addListener(_onLarger);
    unawaited(_start());
  }

  Future<void> _start() async {
    setState(() => _problem = null);
    Core? core;
    try {
      core = await widget.start(folder: widget.folder, hasTerminal: widget.hasTerminal);
      final looks = readLooks(await fetchLooks(core.door));
      // The window closed in the meantime.
      if (!mounted || _isOver) return await _stop(core);
      _core = core;
      larger.percent = looks.size;
      _choosing = Choosing(core.settings);
      _making = Making(core, onMade: _onMade, isSeen: (what) => what == ofWindow ? _isNew : _following?.row?.tabs.isEmpty ?? true, say: (words) => _projects.currentState?.toasts.say(words));
      _wearing = Wearing(core.door, looks, say: (words) => _projects.currentState?.toasts.say(words))..addListener(_again);
      _ears = Ears.of(core.door);
      _following = Following(core.door)..addListener(_name);
      // Another program can get its address now, and must not hear the key. All that shows stays.
      unawaited(core.end.then((_) => core!.door.close()));
      _again();
    } on Object catch (error) {
      if (core != null) await _stop(core);
      if (mounted) setState(() => _problem = error);
    }
  }

  /// Its input closes with the app, so it ends in any case.
  Future<void> _stop(Core core) async {
    try {
      await core.stop();
    } on Object {
      // It ended before.
    }
  }

  void _again() => mounted ? setState(() {}) : null;

  void _onLarger() {
    if (_wearing case final wearing? when wearing.looks.size != larger.percent) wearing.looks = wearing.looks.copy(size: larger.percent);
  }

  /// Ctrl and a comma, as in many programs. And Ctrl-F where nothing with words has the keyboard.
  KeyEventResult _onKey(KeyEvent event) {
    if (_settings == null && !_isNew && Finding.onKey(event)) return KeyEventResult.handled;
    final keys = HardwareKeyboard.instance, isMac = defaultTargetPlatform == TargetPlatform.macOS;
    final hasOwn = isMac ? keys.isMetaPressed && !keys.isControlPressed : keys.isControlPressed && !keys.isMetaPressed;
    if (event is! KeyDownEvent || !hasOwn || keys.isAltPressed || event.logicalKey != LogicalKeyboardKey.comma || _wearing == null) return KeyEventResult.ignored;
    _open(_settings == null ? 'Look' : null);
    return KeyEventResult.handled;
  }

  /// Only one of them is above the rest.
  void _open(String? page) {
    _openNew(isNew: false);
    setState(() => _settings = page);
  }

  /// Without its window, nobody wants the project any more that it was about to make.
  void _openNew({bool isNew = true}) {
    if (!isNew && _making?.what == ofWindow) _making!.cancel();
    setState(() {
      _settings = null;
      _isNew = isNew;
      _making?.forget();
    });
  }

  void _onMade(Made made) {
    if (made.step case final step?) setState(() => _begins[made.at] = step);
    final Made(:leftOut) = made;
    if (leftOut > 0) _projects.currentState?.toasts.say('${leftOut == 1 ? '1 file was' : '$leftOut files were'} not copied: hidden ones, links, and names that do not work on every system');
  }

  /// What the window is called: as the project that shows.
  void _name() {
    final following = _following!, row = following.row, sides = following.sides;
    if (row != null) _arranging ??= Arranging(following.door, row.arrangement);
    final at = sides.all.isEmpty ? null : sides.all[sides.active].on, tab = row?.tabs.where((tab) => tab.at == at).firstOrNull;
    system.setTitle(tab == null ? 'Cakrawala' : '${tab.title} · Cakrawala');
  }

  /// Nothing that somebody typed goes away with the window.
  Future<AppExitResponse> _onExit() async {
    // It asks already.
    if (_isLeaving) return AppExitResponse.cancel;
    _isLeaving = true;
    try {
      if (!(await _projects.currentState?.leaveAll() ?? true)) return AppExitResponse.cancel;
    } finally {
      _isLeaving = false;
    }
    _isOver = true;
    _aloud.end();
    if (_core case final core?) {
      await _arrive(core.door);
      await _stop(core);
    }
    return AppExitResponse.exit;
  }

  /// What somebody did last has to arrive before the core ends. Nobody waits long for that.
  Future<void> _arrive(Door door) async {
    _arranging?.keepNow();
    _wearing?.keepNow();
    try {
      await door.arrived().timeout(const Duration(seconds: 1));
    } on TimeoutException {
      // Then it is as before the next time.
    }
  }

  /// The same one for as long as the app runs, so what a tab loads stays.
  Server _serverOf(int at) => _servers[at] ??= Server(_core!.door, at, ears: _ears!.hear);
  final _servers = <int, Server>{};

  Future<void> _chooseFolder() async {
    if (await system.chooseFolder('Open a project') case final folder?) await Core.bring(folder);
  }

  @override
  void dispose() {
    FocusManager.instance
      ..removeLateKeyEventHandler(larger.onKey)
      ..removeLateKeyEventHandler(_onKey);
    larger.removeListener(_onLarger);
    _aloud.end();
    _closing.dispose();
    _following?.dispose();
    _wearing?.dispose();
    _arranging?.dispose();
    _choosing?.dispose();
    _making?.dispose();
    _isTelling.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final following = _following, wearing = _wearing, problem = _problem;
    final settings = _settings, making = _making;
    return App.window(looks: wearing?.looks, menu: wearing == null ? null : LookMenu(wearing),
      settings: wearing == null ? null : WindowButton(
        words: 'Settings', sign: Signs.settings, isOpen: settings != null, onPress: () => _open(settings == null ? 'Look' : null),
      ),
      above: _isNew && making != null ? NewProject(making: making, onClose: () => _openNew(isNew: false)) : settings == null || wearing == null ? null : SettingsWindow(
        choosing: _choosing!, wearing: wearing, page: settings, onClose: () => _open(null), onPutBack: () => _arranging?.putBack(),
        onTerminal: () => _arranging?.show('Terminal'), busy: () async => _projects.currentState?.busyNow(),
      ),
      child: problem != null
        ? _Alone(child: _Problem(problem, onAgain: _start))
        : following == null || wearing == null
        ? _Alone(child: Builder(builder: (context) => Text('Starting…', style: Look.of(context).words(colour: Look.of(context).colours.soft))))
        : Projects(
            key: _projects, following: following, wearing: wearing, leaving: _leaving, chooseFolder: _chooseFolder, onNew: _openNew,
            start: (_) => StartScreen(
              door: following.door, making: making!, say: (words) => _projects.currentState?.toasts.say(words), onNew: _openNew, chooseFolder: _chooseFolder,
            ),
            build: (at, state, {required isUnderTab, required isShown}) => Board(
              at: at, state: state, server: _serverOf(at), arranging: _arranging!, hasTerminal: following.row!.hasTerminal, isTelling: _isTelling, leaving: _leaving,
              isUnderTab: isUnderTab, onSettings: () => _open('Terminal'), begin: _begins[at],
            ),
          ));
  }
}

/// Under a row without tabs.
class _Alone extends StatelessWidget {
  const _Alone({required this.child});
  final Widget child;

  @override
  Widget build(BuildContext context) => Column(crossAxisAlignment: CrossAxisAlignment.start, spacing: Gaps.s, children: [const WindowRow(), Expanded(child: child)]);
}

/// Why there is nothing to see. That another window has the project is no mistake.
class _Problem extends StatelessWidget {
  const _Problem(this.why, {required this.onAgain});
  final Object why;
  final Future<void> Function() onAgain;

  @override
  Widget build(BuildContext context) => Align(alignment: Alignment.topCenter, child: Padding(padding: const EdgeInsets.only(top: Gaps.s), child: Message(
    kind: why is Elsewhere ? 'note' : 'wrong', isSaid: true, acts: [if (why is! Elsewhere) Button('Try again', onPress: () => unawaited(onAgain()))],
    child: Text(wordsOf(why)),
  )));
}

/// In the place of a part that broke while it was drawn, however large that place is.
@visibleForTesting
class Broken extends StatelessWidget {
  const Broken();

  @override
  Widget build(BuildContext context) => const LimitedBox(
    maxWidth: 400,
    child: Text(
      'This part cannot be shown. This is a bug on our side. Your files are as they were. Open another tab, or start the app again.',
      textDirection: TextDirection.ltr, style: TextStyle(fontFamily: Fonts.text, fontSize: Fonts.calm, color: Color(0xffd0453b)),
    ),
  );
}
