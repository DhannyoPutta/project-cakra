// The settings, above everything else in the window. There is nothing to save: each change counts at once.

import 'dart:async';

import 'package:flutter/widgets.dart';

import '../core/door.dart';
import '../look/theme.dart';
import '../look/wear.dart';
import '../named.dart';
import '../parts/button.dart';
import '../parts/choice.dart';
import '../parts/marking.dart';
import '../parts/message.dart';
import '../parts/press.dart';
import '../parts/scrolled.dart';
import '../parts/swatches.dart';
import '../parts/window.dart';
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
  late String _page = widget.page;

  @override
  void initState() {
    super.initState();
    unawaited(widget.choosing.change());
  }

  @override
  Widget build(BuildContext context) => WindowAbove(
    title: 'Settings', note: 'Each change counts at once', closeWords: 'Close the settings', onClose: widget.onClose, width: 760, height: 520, isWhole: true,
    child: _inside(Look.of(context)),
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
