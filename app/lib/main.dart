import 'dart:async';
import 'dart:ui';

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
import 'parts/message.dart';
import 'projects.dart';
import 'story/on_board.dart';
import 'system/licences.dart';
import 'system/system.dart';
import 'tabs/row.dart' show Wearing;
import 'terminal/ears.dart';
import 'viewer/viewer.dart';

/// `cakrawala-app [--terminal] [FOLDER]`
void main(List<String> words) {
  WidgetsFlutterBinding.ensureInitialized();
  addLicences();
  // A part that breaks says so in its place, and the rest goes on.
  ErrorWidget.builder = (_) => const _Broken();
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
  final _projects = GlobalKey<ProjectsState>(), _leaving = <int, Leave>{}, _isTelling = Telling();
  Core? _core;
  Following? _following;
  Wearing? _wearing;
  Ears? _ears;
  Arranging? _arranging;
  String? _problem;
  bool _isOver = false, _isLeaving = false;

  @override
  void initState() {
    super.initState();
    _closing;
    unawaited(_start());
  }

  Future<void> _start() async {
    setState(() => _problem = null);
    try {
      final core = _core = await widget.start(folder: widget.folder, hasTerminal: widget.hasTerminal);
      final looks = readLooks(await fetchLooks(core.door));
      if (!mounted) return unawaited(core.stop());
      _wearing = Wearing(core.door, looks, say: (words) => _projects.currentState?.toasts.say(words))..addListener(_again);
      _ears = Ears.of(core.door);
      _following = Following(core.door)..addListener(_name);
      unawaited(core.end.then((_) {
        // Another program can get its address now, and must not hear the key.
        core.door.close();
        if (mounted && !_isOver) setState(() => _problem = 'Cakrawala has ended.');
      }));
      _again();
    } on Object catch (error) {
      if (mounted) setState(() => _problem = wordsOf(error));
    }
  }

  void _again() => mounted ? setState(() {}) : null;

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
      if (_problem == null && !(await _projects.currentState?.leaveAll() ?? true)) return AppExitResponse.cancel;
    } finally {
      _isLeaving = false;
    }
    _isOver = true;
    // It keeps what was changed last.
    _arranging?.keepNow();
    await _core?.stop();
    return AppExitResponse.exit;
  }

  /// The same one for as long as the app runs, so what a tab loads stays.
  Server _serverOf(int at) => _servers[at] ??= Server(_core!.door, at, ears: _ears!.hear);
  final _servers = <int, Server>{};

  Future<void> _chooseFolder() async {
    if (await system.chooseFolder('Open a project') case final folder?) await Core.bring(folder);
  }

  @override
  void dispose() {
    _closing.dispose();
    _following?.dispose();
    _wearing?.dispose();
    _arranging?.dispose();
    _isTelling.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final following = _following, wearing = _wearing, problem = _problem;
    return App(looks: wearing?.looks, child: problem != null
        ? _Problem(problem, onAgain: _following == null ? _start : null)
        : following == null || wearing == null
        ? Builder(builder: (context) => Text('Starting…', style: Look.of(context).words(colour: Look.of(context).colours.soft)))
        : Projects(
            key: _projects, following: following, wearing: wearing, leaving: _leaving, chooseFolder: _chooseFolder,
            build: (at, state, {required isUnderTab, required isShown}) => Board(
              at: at, state: state, server: _serverOf(at), arranging: _arranging!, hasTerminal: following.row!.hasTerminal, isTelling: _isTelling, leaving: _leaving,
              isUnderTab: isUnderTab,
            ),
          ));
  }
}

/// Why there is nothing to see.
class _Problem extends StatelessWidget {
  const _Problem(this.words, {required this.onAgain});
  final String words;
  final Future<void> Function()? onAgain;

  @override
  Widget build(BuildContext context) => Align(alignment: Alignment.topCenter, child: Padding(padding: const EdgeInsets.only(top: Gaps.s), child: Message(
    kind: 'wrong', isSaid: true, acts: [if (onAgain != null) Button('Try again', onPress: () => unawaited(onAgain!()))], child: Text(words),
  )));
}

class _Broken extends StatelessWidget {
  const _Broken();

  @override
  Widget build(BuildContext context) => const Text(
    'Something went wrong here. The rest still works.', textDirection: TextDirection.ltr,
    style: TextStyle(fontFamily: Fonts.text, fontSize: Fonts.calm, color: Color(0xffd0453b)),
  );
}
