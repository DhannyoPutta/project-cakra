// The terminal in the panel: the shell of the project, in its folder.

import 'dart:async';

import 'package:flutter/foundation.dart';
import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';

import '../look/theme.dart';
import '../look/wear.dart';
import '../parts/above.dart';
import '../parts/button.dart';
import '../parts/marking.dart';
import '../parts/message.dart';
import '../parts/question.dart';
import '../xterm/xterm.dart' show TerminalView;
import 'shell.dart';
import 'shell_screen.dart';

class Terminal extends StatelessWidget {
  const Terminal({super.key, required this.shell, required this.onLeave, this.onSettings});

  /// Nothing if the terminal is switched off.
  final ShellScreen? shell;

  /// The keyboard goes back to the tab.
  final VoidCallback onLeave;

  /// Opens the settings, where it can be switched on.
  final VoidCallback? onSettings;

  @override
  Widget build(BuildContext context) {
    final look = Look.of(context), shell = this.shell;
    return Padding(
      padding: const EdgeInsets.fromLTRB(Gaps.l, Gaps.m, Gaps.xs, Gaps.xs),
      child: shell != null ? _Seen(key: ObjectKey(shell), shell: shell, onLeave: onLeave) : Align(alignment: Alignment.topLeft, child: ConstrainedBox(
        constraints: const BoxConstraints(maxWidth: 432),
        child: Column(crossAxisAlignment: CrossAxisAlignment.start, mainAxisSize: MainAxisSize.min, spacing: Gaps.m, children: [
          DefaultTextStyle(style: look.words(colour: look.colours.soft), child: const Marking(child: Text(
            'The terminal is switched off, because it can do anything on this computer that you can. You can switch it on in the settings.',
          ))),
          if (onSettings case final open?) Button('Open the settings', onPress: open),
        ]),
      )),
    );
  }
}

/// It listens only as long as it shows.
class _Seen extends StatefulWidget {
  const _Seen({super.key, required this.shell, required this.onLeave});
  final ShellScreen shell;
  final VoidCallback onLeave;

  @override
  State<_Seen> createState() => _SeenState();
}

class _SeenState extends State<_Seen> {
  late final AppLifecycleListener _window = AppLifecycleListener(onStateChange: (_) => _look());
  bool _isShown = true;

  ShellScreen get _shell => widget.shell;

  @override
  void initState() {
    super.initState();
    _window;
    _shell.addListener(_onTold);
    _settle();
  }

  @override
  void didChangeDependencies() {
    super.didChangeDependencies();
    _isShown = Visibility.of(context);
    _settle();
  }

  @override
  void activate() {
    super.activate();
    _settle();
  }

  @override
  void deactivate() {
    _shell.leave();
    super.deactivate();
  }

  @override
  void dispose() {
    _window.dispose();
    _shell
      ..removeListener(_onTold)
      ..rest();
    super.dispose();
  }

  void _onTold() {
    setState(() {});
    _settle();
  }

  bool _isSettling = false;

  /// Once it has its size.
  void _settle() {
    if (_isSettling) return;
    _isSettling = true;
    WidgetsBinding.instance.addPostFrameCallback((_) {
      _isSettling = false;
      if (!mounted) return;
      _look();
      if (_isShown) _shell.take(isByKey: HardwareKeyboard.instance.logicalKeysPressed.isNotEmpty);
    });
  }

  void _look() {
    final state = WidgetsBinding.instance.lifecycleState, isSeen = state != AppLifecycleState.hidden && state != AppLifecycleState.paused && state != AppLifecycleState.detached;
    _isShown && isSeen ? _shell.hear() : _shell.rest();
  }

  KeyEventResult _onKey(FocusNode _, KeyEvent event) {
    final keys = HardwareKeyboard.instance;
    if (event.logicalKey == LogicalKeyboardKey.f6) {
      if (event is KeyDownEvent) widget.onLeave();
      return KeyEventResult.handled;
    }
    if (event is KeyUpEvent) return KeyEventResult.ignored;
    final hand = handOf(
      event.logicalKey.keyLabel, event.physicalKey, isMac: defaultTargetPlatform == TargetPlatform.macOS,
      hasControl: keys.isControlPressed, hasShift: keys.isShiftPressed, hasAlt: keys.isAltPressed, hasMeta: keys.isMetaPressed,
    );
    // Without something to copy, it is for the program.
    if (hand == null || hand == 'copy' && (_shell.chosen.selection?.isEmpty ?? true)) return KeyEventResult.ignored;
    unawaited(hand == 'copy' ? _shell.chosen.copy() : _shell.chosen.paste());
    return KeyEventResult.handled;
  }

  @override
  Widget build(BuildContext context) => Column(crossAxisAlignment: CrossAxisAlignment.stretch, spacing: Gaps.s, children: [
    if (_shell.problem case final problem?) Message(kind: 'note', isSaid: true, child: Text(problem)),
    Expanded(child: ListenableBuilder(
      listenable: _shell.chosen,
      builder: (context, screen) => Stack(fit: StackFit.expand, children: [
        AbsorbPointer(absorbing: _shell.chosen.waiting > 0, child: screen),
        if (_shell.chosen.waiting > 0) _AskPaste(_shell.chosen.waiting, onAnswer: ({required isYes}) => _shell.chosen.answer(isYes: isYes)),
      ]),
      child: TerminalView(_shell.terminal, controller: _shell.chosen, focusNode: _shell.focus, onKeyEvent: _onKey, label: 'Terminal. F6 leaves it'),
    )),
  ]);
}

/// Before lines are pasted into a shell that runs each of them at once.
class _AskPaste extends StatelessWidget {
  const _AskPaste(this.lines, {required this.onAnswer});
  final int lines;
  final void Function({required bool isYes}) onAnswer;

  @override
  Widget build(BuildContext context) => Center(child: SizedBox(width: 320, child: Raised(child: Question(
    about: 'A question before it is pasted', title: lines == 1 ? 'Paste 1 line?' : 'Paste $lines lines?', onLeave: () => onAnswer(isYes: false),
    acts: [
      Button('Cancel', onPress: () => onAnswer(isYes: false)),
      Ready(what: '$lines', builder: (context, isReady) => Button('Paste', kind: 'main', isOff: !isReady, onPress: () => onAnswer(isYes: true))),
    ],
    children: [Text(lines == 1 ? 'It runs at once in this shell.' : 'Each line runs at once in this shell.')],
  ))));
}
