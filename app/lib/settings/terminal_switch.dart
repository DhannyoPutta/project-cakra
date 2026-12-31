// Whether the app has a terminal. A terminal can do all that the user can, so nobody gets one by one wrong click.

import 'dart:async';

import 'package:flutter/widgets.dart';

import '../look/theme.dart';
import '../named.dart';
import '../names.dart';
import '../parts/button.dart';
import '../parts/choice.dart';
import '../parts/message.dart';
import 'settings_window.dart' show SettingRow;

class TerminalSwitch extends StatefulWidget {
  const TerminalSwitch({super.key, required this.isOn, required this.busy, required this.onSwitch});
  final bool isOn;

  /// The projects in whose terminal a program runs. It would end with the terminal. Null if nobody knows.
  final Future<List<String>?> Function() busy;
  final Future<void> Function(bool isOn) onSwitch;

  @override
  State<TerminalSwitch> createState() => _TerminalSwitchState();
}

class _TerminalSwitchState extends State<TerminalSwitch> {
  /// What has to be answered before it is switched, or nothing.
  String? _asks;
  bool _isBusy = false;

  Future<void> _turn(bool isOn) async {
    if (_isBusy) return;
    if (_asks != null) return setState(() => _asks = null);
    if (isOn) return setState(() => _asks = 'A terminal can do everything that you can do on this computer, without asking.');
    _isBusy = true;
    final running = await widget.busy();
    _isBusy = false;
    if (!mounted) return;
    if (running?.isEmpty ?? false) return _go();
    setState(() => _asks = running == null
        ? 'Nobody could find out whether a program still runs in the terminal. If one does, it stops, and what it has not saved is lost.'
        : 'A program still runs in the terminal of ${listed(running)}. It stops, and what it has not saved is lost.');
  }

  Future<void> _go() async {
    setState(() => _asks = null);
    _isBusy = true;
    await widget.onSwitch(!widget.isOn);
    _isBusy = false;
  }

  @override
  Widget build(BuildContext context) {
    final asks = _asks, isOn = widget.isOn;
    return Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
      SettingRow(
        'Terminal in the app', about: 'Your own shell, in the folder of the project, as a tab beside the cards', isLast: true,
        child: Switch('Terminal in the app', isOn: isOn, onTurn: (isOn) => unawaited(_turn(isOn)), child: const SizedBox()),
      ),
      if (asks != null)
        Padding(padding: const EdgeInsets.only(bottom: Gaps.s), child: Message(kind: 'note', isSaid: true, acts: [
          // The main one never stops what runs, as when the window closes.
          Button(isOn ? 'Keep it on' : 'Cancel', kind: isOn ? 'main' : 'plain', onPress: () => setState(() => _asks = null)),
          Button(isOn ? 'Stop it and turn it off' : 'Turn it on', kind: isOn ? 'plain' : 'main', onPress: () => unawaited(_go())),
        ], child: Named(asks))),
    ]);
  }
}
