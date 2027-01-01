// The row on top: a tab for each project that is open, and the + for one that was open before.

import 'dart:async';

import 'package:flutter/widgets.dart';

import '../core/door.dart';
import '../core/server.dart';
import '../core/teller.dart';
import '../look/theme.dart';
import '../look/wear.dart';
import '../parts/button.dart';
import '../parts/hint.dart';
import '../parts/line.dart';
import '../parts/menu.dart';
import '../parts/popup.dart';
import '../parts/tabs.dart';
import '../system/own_frame.dart';
import 'row.dart';
import 'window_row.dart';

/// What the row needs to open and to close projects.
typedef Opening = ({Door door, Say say, Wearing wearing, Future<void> Function()? chooseFolder, VoidCallback? onNew});

class TabRow extends StatelessWidget {
  const TabRow({
    super.key, required this.tabs, required this.ends, required this.at, required this.isFirst, required this.isLast, required this.opening, required this.onChoose, required this.onClose,
    required this.onTake, required this.onMenu, required this.focusOf,
  });

  final List<ProjectTab> tabs;

  /// What tells those with the same title apart, also from the ones in the other row.
  final Map<int, String> ends;
  final int at;

  /// Whether it has the logo at its left end, and the buttons of the window above its right one.
  final bool isFirst, isLast;
  final Opening opening;
  final ValueChanged<int> onChoose;
  final ValueChanged<ProjectTab> onClose;

  /// To move one to the other side.
  final void Function(PointerDownEvent event, ProjectTab tab) onTake;
  final void Function(FocusNode opener, Offset? at, ProjectTab tab) onMenu;
  final FocusNode Function(int at) focusOf;

  static const height = Heights.row + Gaps.xs;

  /// A tab is never narrower. If there is no room for all of them, the row scrolls.
  static const _least = 96.0;

  /// All words of a tab have lines of whole pixels, or they do not stand on the same one.
  static const _line = 19.0;

  Widget _tabs(BuildContext context, BoxConstraints room) {
    final least = tabs.length * (_least + 2);
    final all = Tabs(
      isTop: true, at: tabs.indexWhere((tab) => tab.at == at), count: tabs.length, onGo: (next) => onChoose(tabs[next].at),
      children: [
        for (final tab in tabs)
          _OneTab(
            key: ValueKey(tab.at), tab: tab, end: ends[tab.at], isOn: tab.at == at, close: closeWords(tab, ends), focus: focusOf(tab.at), onPress: () => onChoose(tab.at),
            onClose: () => onClose(tab), onTake: (event) => onTake(event, tab), onMenu: (opener, at) => onMenu(opener, at, tab),
          ),
      ],
    );
    return least > room.maxWidth ? SingleChildScrollView(scrollDirection: Axis.horizontal, child: SizedBox(width: least, child: all)) : all;
  }

  @override
  Widget build(BuildContext context) => Semantics(
    container: true, explicitChildNodes: true, label: 'Open projects',
    child: SizedBox(height: height, child: Row(children: [
      if (isFirst) const WindowBegin(),
      Expanded(child: CustomMultiChildLayout(delegate: _InRow(), children: [
        if (tabs.isNotEmpty) LayoutId(id: #tabs, child: LayoutBuilder(builder: _tabs)),
        LayoutId(id: #adder, child: _Adder(opening)),
        LayoutId(id: #free, child: const Grip()),
      ])),
      if (isLast) SizedBox(width: WindowButtons.room),
    ])),
  );
}

/// The tabs, the + beside them, and the rest is free. Some of it always is, so that somebody can take the window.
class _InRow extends MultiChildLayoutDelegate {
  static const _free = 48.0;

  @override
  void performLayout(Size size) {
    final adder = layoutChild(#adder, BoxConstraints.loose(size));
    var x = 0.0;
    if (hasChild(#tabs)) {
      final most = (size.width - adder.width - Gaps.xs - _free).clamp(0.0, double.infinity);
      x = layoutChild(#tabs, BoxConstraints(maxWidth: most, minHeight: size.height, maxHeight: size.height)).width + Gaps.xs;
      positionChild(#tabs, Offset.zero);
    }
    positionChild(#adder, Offset(x, (size.height - adder.height) / 2));
    x += adder.width;
    layoutChild(#free, BoxConstraints.tight(Size((size.width - x).clamp(0.0, double.infinity), size.height)));
    positionChild(#free, Offset(x, 0));
  }

  @override
  bool shouldRelayout(_InRow old) => false;
}

class _OneTab extends StatefulWidget {
  const _OneTab({
    super.key, required this.tab, required this.end, required this.isOn, required this.close, required this.focus, required this.onPress, required this.onClose,
    required this.onTake, required this.onMenu,
  });

  final ProjectTab tab;
  final String? end;
  final bool isOn;
  final String close;
  final FocusNode focus;
  final VoidCallback onPress, onClose;
  final PointerDownEventListener onTake;
  final void Function(FocusNode opener, Offset? at) onMenu;

  @override
  State<_OneTab> createState() => _OneTabState();
}

class _OneTabState extends State<_OneTab> {
  bool _isOver = false;

  @override
  void initState() {
    super.initState();
    if (widget.isOn) _show();
  }

  @override
  void didUpdateWidget(_OneTab old) {
    super.didUpdateWidget(old);
    if (widget.isOn && !old.isOn) _show();
  }

  /// If the row scrolls.
  void _show() => WidgetsBinding.instance.addPostFrameCallback((_) {
    if (mounted) {
      for (final policy in const [ScrollPositionAlignmentPolicy.keepVisibleAtEnd, ScrollPositionAlignmentPolicy.keepVisibleAtStart]) {
        unawaited(Scrollable.ensureVisible(context, alignmentPolicy: policy));
      }
    }
  });

  @override
  Widget build(BuildContext context) {
    final _OneTab(:tab, :end, :isOn, :close, :focus, :onPress, :onClose, :onTake, :onMenu) = widget;
    final look = Look.of(context), colours = look.colours, mark = markOf(tab);
    const round = Radius.circular(Shapes.roundPanel);
    return MouseRegion(
      onEnter: (_) => setState(() => _isOver = true), onExit: (_) => setState(() => _isOver = false),
      child: Container(
        height: TabRow.height, constraints: const BoxConstraints(minWidth: TabRow._least), padding: const EdgeInsets.only(left: Gaps.l, right: Gaps.xs),
        decoration: BoxDecoration(color: isOn ? colours.panel : _isOver ? colours.tabHover : null, borderRadius: const BorderRadius.vertical(top: round)),
        child: DefaultTextStyle(
          style: look.words(size: Fonts.calm, line: TabRow._line, colour: isOn ? colours.text : colours.soft),
          child: Row(mainAxisSize: MainAxisSize.min, mainAxisAlignment: MainAxisAlignment.spaceBetween, spacing: Gaps.s, children: [
            Flexible(child: Hint(words: tab.folder, child: Tab(
              [tab.title, ?end, ?mark?.word].join(' '), isOn: isOn, focus: focus, onPress: onPress, onPointerDown: onTake, onMenu: onMenu,
              child: ShrinkingLine(gap: Gaps.s, children: [
                Text(tab.title, maxLines: 1, softWrap: false, overflow: TextOverflow.ellipsis, style: const TextStyle(fontWeight: Fonts.strong)),
                if (end != null)
                  ConstrainedBox(
                    constraints: const BoxConstraints(maxWidth: 220),
                    child: Text(end, maxLines: 1, softWrap: false, overflow: TextOverflow.ellipsis, style: look.words(size: Fonts.small, line: TabRow._line, colour: colours.soft, isCode: true)),
                  ),
                // On the page itself, the red of the cards would be hard to read.
                if (mark != null)
                  Text(mark.word, softWrap: false, style: look.words(
                    size: Fonts.tag, line: TabRow._line, colour: mark.tone == 'extreme' && !isOn ? colours.wrong : look.tone(mark.tone),
                  )),
              ]),
            ))),
            SignButton(words: close, sign: Signs.close, isLow: true, onPress: onClose),
          ]),
        ),
      ),
    );
  }
}

typedef _Known = ({String id, String name, String folder});

class _Adder extends StatefulWidget {
  const _Adder(this.opening);
  final Opening opening;

  @override
  State<_Adder> createState() => _AdderState();
}

class _AdderState extends State<_Adder> {
  final _opener = FocusNode();
  List<_Known>? _known;

  @override
  void dispose() {
    _opener.dispose();
    super.dispose();
  }

  void _close() => mounted ? setState(() => _known = null) : null;

  Future<void> _try(Future<void> Function() work) async {
    try {
      await work();
    } on Object catch (error) {
      _close();
      widget.opening.say(wordsOf(error));
    }
  }

  Future<void> _open() => _try(() async {
    final all = await fetchKnown(widget.opening.door);
    if (mounted) setState(() => _known = [for (final one in all) (id: one['id'], name: one['name'], folder: one['folder'])]);
  });

  /// Closes the small window first.
  void _then(Future<void> Function() work) {
    _close();
    _opener.requestFocus();
    unawaited(_try(work));
  }

  @override
  Widget build(BuildContext context) {
    final known = _known, look = Look.of(context), choose = widget.opening.chooseFolder, onNew = widget.opening.onNew;
    return Popup(
      title: 'Projects you opened before', opener: _opener, isOpen: known != null, onClose: _close,
      children: [
        for (final (:id, :name, :folder) in known ?? const <_Known>[]) Item(name, below: folder, onPress: () => _then(() => openKnown(widget.opening.door, id))),
        if (known?.isEmpty ?? false) const PopupWords(child: Text('None besides those that are open.')),
        if (onNew != null) Item('New project…', isApart: true, onPress: () => _then(() async => onNew())),
        if (choose != null) Item('Choose a folder…', isApart: onNew == null, onPress: () => _then(choose)),
        PopupWords(child: Text.rich(TextSpan(children: [
          TextSpan(text: choose == null ? 'For any other folder, type ' : 'Or type '),
          TextSpan(text: 'cakrawala board FOLDER', style: look.words(size: Fonts.small, isCode: true, colour: look.colours.soft)),
          const TextSpan(text: ' in a terminal. It opens here as a tab.'),
        ]))),
      ],
      child: SignButton(words: 'Open another project', sign: Signs.add, focus: _opener, ring: 0, isOpen: known != null, onPress: () => known == null ? unawaited(_open()) : _close()),
    );
  }
}
