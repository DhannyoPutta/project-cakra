// The settings, above everything else in the window. There is nothing to save: each change counts at once.

import 'dart:async';

import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';

import '../core/door.dart';
import '../look/theme.dart';
import '../look/wear.dart';
import '../named.dart';
import '../parts/above.dart';
import '../parts/button.dart';
import '../parts/choice.dart';
import '../parts/marking.dart';
import '../parts/message.dart';
import '../parts/press.dart';
import '../parts/scrolled.dart';
import '../parts/swatches.dart';
import '../system/larger.dart';
import '../system/system.dart';
import '../tabs/look_menu.dart' show themeWords;
import '../tabs/row.dart' show Wearing;
import 'about.dart';
import 'limit.dart';
import 'settings.dart';
import 'terminal_switch.dart';

/// The pages, in their order.
const settingsPages = ['Look', 'Running', 'Terminal', 'About'];

class SettingsWindow extends StatefulWidget {
  const SettingsWindow({
    super.key, required this.choosing, required this.wearing, required this.onClose, required this.onPutBack, required this.onTerminal, required this.busy,
    this.page = 'Look',
  });

  final Choosing choosing;
  final Wearing wearing;
  final VoidCallback onClose;

  /// Brings all areas around the cards back to where they were at first.
  final VoidCallback onPutBack;

  /// The terminal is there now.
  final VoidCallback onTerminal;

  /// The projects in whose terminal a program runs.
  final Future<List<String>?> Function() busy;

  /// Which one shows first.
  final String page;

  @override
  State<SettingsWindow> createState() => _SettingsWindowState();
}

class _SettingsWindowState extends State<SettingsWindow> {
  final _scope = FocusScopeNode(traversalEdgeBehavior: TraversalEdgeBehavior.closedLoop), _focus = FocusNode(skipTraversal: true);
  late String _page = widget.page;
  FocusNode? _before;
  bool _hasFocus = false;

  @override
  void initState() {
    super.initState();
    _before = FocusManager.instance.primaryFocus;
    _focus.requestFocus();
    unawaited(widget.choosing.change());
  }

  @override
  void dispose() {
    final before = _before;
    WidgetsBinding.instance.addPostFrameCallback((_) {
      if (before != null && (before.context?.mounted ?? false) && before.canRequestFocus) before.requestFocus();
    });
    _focus.dispose();
    _scope.dispose();
    super.dispose();
  }

  /// Its letters are not for what lies below, but a field still has to get them.
  KeyEventResult _onKey(FocusNode _, KeyEvent event) {
    final keys = HardwareKeyboard.instance;
    if (event is KeyDownEvent && event.logicalKey == LogicalKeyboardKey.escape) {
      widget.onClose();
      return KeyEventResult.handled;
    }
    final isLetter = event.character != null && !keys.isControlPressed && !keys.isMetaPressed && !keys.isAltPressed && event.logicalKey != LogicalKeyboardKey.tab;
    return isLetter && !isTyping() ? KeyEventResult.handled : KeyEventResult.ignored;
  }

  @override
  Widget build(BuildContext context) {
    final look = Look.of(context), colours = look.colours;
    return BlockSemantics(child: Stack(fit: StackFit.expand, children: [
      GestureDetector(
        behavior: HitTestBehavior.opaque, onTap: widget.onClose, excludeFromSemantics: true,
        child: ColoredBox(color: look.side == 'dark' ? const Color(0x73000000) : const Color(0x471d2430)),
      ),
      Padding(padding: const EdgeInsets.fromLTRB(Gaps.l, 48, Gaps.l, Gaps.l), child: Center(child: ConstrainedBox(
        constraints: const BoxConstraints(maxWidth: 760, maxHeight: 520),
        child: Semantics(
          container: true, explicitChildNodes: true, scopesRoute: true, namesRoute: true, label: 'Settings', focusable: true, focused: _hasFocus,
          child: FocusScope(node: _scope, onKeyEvent: _onKey, child: Focus(
            focusNode: _focus, includeSemantics: false, onFocusChange: (_) => setState(() => _hasFocus = _focus.hasPrimaryFocus),
            child: Container(
              decoration: BoxDecoration(
                color: colours.panel, border: Border.all(color: colours.edge, width: Shapes.line), borderRadius: BorderRadius.circular(Shapes.roundPanel),
                boxShadow: [shadowOf(colours)],
              ),
              child: DefaultTextStyle(style: look.words(size: Fonts.calm, line: Fonts.line), child: Column(
                crossAxisAlignment: CrossAxisAlignment.stretch, children: [_top(look), Expanded(child: _inside(look))],
              )),
            ),
          )),
        ),
      ))),
    ]));
  }

  Widget _top(Look look) => Container(
    height: 46, padding: const EdgeInsets.only(left: Gaps.xl, right: Gaps.s),
    decoration: BoxDecoration(border: Border(bottom: BorderSide(color: look.colours.edge, width: Shapes.line))),
    child: Row(spacing: Gaps.s, children: [
      Semantics(header: true, child: Text('Settings', style: look.words(size: Fonts.title, line: Fonts.line, weight: Fonts.strong))),
      Expanded(child: Text(
        'Each change counts at once', textAlign: TextAlign.end, maxLines: 1, overflow: TextOverflow.ellipsis,
        style: look.words(size: Fonts.calm, line: Fonts.line, colour: look.colours.soft),
      )),
      SignButton(words: 'Close the settings', sign: Signs.close, onPress: widget.onClose),
    ]),
  );

  Widget _inside(Look look) => LayoutBuilder(builder: (context, room) => Row(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
    Container(
      width: room.maxWidth < 560 ? 112 : 168, padding: const EdgeInsets.symmetric(horizontal: Gaps.s, vertical: Gaps.m),
      decoration: BoxDecoration(border: Border(right: BorderSide(color: look.colours.edge, width: Shapes.line))),
      child: SingleChildScrollView(primary: false, child: _pages(look)),
    ),
    Expanded(child: ListenableBuilder(
      listenable: Listenable.merge([widget.choosing, widget.wearing, larger]),
      builder: (context, _) => switch (_page) {
        'About' => About(settings: widget.choosing.now),
        final page => Scrolled.one(
          key: ValueKey(page), about: page, padding: const EdgeInsets.symmetric(horizontal: Gaps.xl, vertical: Gaps.m),
          Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: page == 'Look' ? _look(context) : _chosen(page)),
        ),
      },
    )),
  ]));

  Widget _pages(Look look) {
    final colours = look.colours;
    return OneBy(
      words: 'Pages of the settings', at: settingsPages.indexOf(_page), names: settingsPages, onPick: (i) => setState(() => _page = settingsPages[i]),
      builder: (context, isFocused, one) => Column(crossAxisAlignment: CrossAxisAlignment.stretch, spacing: 2, children: [
        for (final (i, page) in settingsPages.indexed)
          one(i, (isOver) => CustomPaint(
            foregroundPainter: isFocused && page == _page ? RingPainter(colours.main, round: Shapes.roundButton, away: -Shapes.focus) : null,
            child: Container(
              height: 32, alignment: Alignment.centerLeft, padding: const EdgeInsets.symmetric(horizontal: Gaps.m),
              decoration: BoxDecoration(
                color: page == _page ? colours.card : isOver ? colours.tabHover : null, borderRadius: BorderRadius.circular(Shapes.roundButton),
              ),
              child: Text(page, maxLines: 1, overflow: TextOverflow.ellipsis, style: look.words(
                size: Fonts.calm, line: Fonts.line, weight: page == _page ? Fonts.strong : Fonts.plain, colour: page == _page ? colours.text : colours.soft,
              )),
            ),
          )),
      ]),
    );
  }

  List<Widget> _look(BuildContext context) {
    final Look(:looks, :side) = Look.of(context);
    final wearing = widget.wearing, size = '${larger.percent}%';
    return [
      SettingRow(
        'Theme', about: 'For the whole app',
        child: OneOf(words: 'Theme', all: themeWords, value: looks.theme, onPick: (theme) => wearing.looks = wearing.looks.copy(theme: theme)),
      ),
      SettingRow(
        'Background of the canvas', about: 'The dark and the light theme each have their own',
        child: Swatches(
          words: 'Background of the canvas', all: [for (final MapEntry(:key, :value) in themes[side]!.canvases.entries) (key, value.back)],
          value: looks.canvas[side]!, onPick: (canvas) => wearing.canvas(side, canvas),
        ),
      ),
      SettingRow(
        'Size of everything', about: 'It stays for the next time. Also with Ctrl and + or −',
        child: Row(mainAxisSize: MainAxisSize.min, spacing: Gaps.xs, children: [
          Button('−', about: 'Smaller', isOff: larger.value <= steps.first, onPress: () => larger.go(-1)),
          Semantics(liveRegion: true, child: SizedBox(width: 52, child: Text(size, textAlign: TextAlign.center))),
          Button('+', about: 'Larger', isOff: larger.value >= steps.last, onPress: () => larger.go(1)),
        ]),
      ),
      SettingRow(
        'Areas around the canvas', about: 'Puts moved and folded areas back where they were at first', isLast: true,
        child: Button('Put back', onPress: widget.onPutBack),
      ),
    ];
  }

  List<Widget> _chosen(String page) {
    final Choosing(:now, :problem, :change) = widget.choosing;
    return [
      if (problem != null)
        Padding(padding: const EdgeInsets.symmetric(vertical: Gaps.s), child: Message(
          kind: 'wrong', isSaid: true, acts: [if (now == null) Button('Try again', onPress: () => unawaited(change()))], child: Named(problem),
        )),
      if (now != null) ...page == 'Running' ? running(now, (changed) => unawaited(change(changed))) : [
        TerminalSwitch(isOn: now.hasTerminal, busy: widget.busy, onSwitch: (isOn) async {
          if (await change({'terminal': isOn}) && isOn) widget.onTerminal();
        }),
      ],
    ];
  }
}

/// One of them: what it is, a sentence about it, and at the right what changes it.
class SettingRow extends StatelessWidget {
  const SettingRow(this.words, {super.key, required this.about, required this.child, this.isLast = false, this.isWrong = false, this.isCode = false});
  final String words, about;
  final Widget child;
  final bool isLast;

  /// The sentence says what is wrong.
  final bool isWrong;

  /// It is a path.
  final bool isCode;

  @override
  Widget build(BuildContext context) {
    final look = Look.of(context), colours = look.colours;
    final said = Column(crossAxisAlignment: CrossAxisAlignment.start, mainAxisSize: MainAxisSize.min, children: [
      Text(words, style: look.words(size: Fonts.calm, line: Fonts.line, weight: Fonts.strong)),
      Semantics(liveRegion: isWrong ? true : null, child: Text(
        about, style: look.words(size: isCode ? Fonts.small : Fonts.calm, line: Fonts.line, isCode: isCode, colour: isWrong ? colours.wrong : colours.soft),
      )),
    ]);
    return Container(
      padding: const EdgeInsets.symmetric(vertical: Gaps.m),
      decoration: isLast ? null : BoxDecoration(border: Border(bottom: BorderSide(color: colours.edge, width: Shapes.line))),
      child: Marking(child: LayoutBuilder(builder: (context, room) => room.maxWidth < 440
          ? Column(crossAxisAlignment: CrossAxisAlignment.start, spacing: Gaps.s, children: [said, child])
          : Row(spacing: Gaps.xl, children: [Expanded(child: said), child]))),
    );
  }
}

/// Opens the folder that a file is in.
Future<String?> showFolderOf(String file) async {
  try {
    await system.openFolder(file.substring(0, file.lastIndexOf(RegExp(r'[/\\]'))));
    return null;
  } on Object catch (error) {
    return wordsOf(error);
  }
}
