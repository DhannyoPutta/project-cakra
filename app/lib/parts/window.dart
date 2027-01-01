// A window above everything else, such as the settings. What lies below it waits, and hears no keys.

import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';

import '../look/theme.dart';
import '../look/wear.dart';
import 'above.dart';
import 'button.dart';
import 'scrolled.dart';

class WindowAbove extends StatefulWidget {
  const WindowAbove({
    super.key, required this.title, required this.closeWords, required this.onClose, required this.child, required this.width, required this.height, this.note = '',
    this.isWhole = false,
  });

  final String title;

  /// Beside the title, and what the cross says to a screen reader.
  final String note, closeWords;

  /// After the cross, Escape, or a click beside it.
  final VoidCallback onClose;
  final Widget child;

  /// It is never larger than this, and smaller if the app is.
  final double width, height;

  /// As high as it may be, and not as what is in it.
  final bool isWhole;

  @override
  State<WindowAbove> createState() => _WindowAboveState();
}

class _WindowAboveState extends State<WindowAbove> {
  final _scope = FocusScopeNode(traversalEdgeBehavior: TraversalEdgeBehavior.closedLoop), _focus = FocusNode(skipTraversal: true);
  FocusNode? _before;
  bool _hasFocus = false;

  @override
  void initState() {
    super.initState();
    _before = FocusManager.instance.primaryFocus;
    _focus.requestFocus();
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
        constraints: BoxConstraints(maxWidth: widget.width, maxHeight: widget.height),
        child: Semantics(
          container: true, explicitChildNodes: true, scopesRoute: true, namesRoute: true, label: widget.title, focusable: true, focused: _hasFocus,
          child: FocusScope(node: _scope, onKeyEvent: _onKey, child: Focus(
            focusNode: _focus, includeSemantics: false, onFocusChange: (_) => setState(() => _hasFocus = _focus.hasPrimaryFocus),
            child: Container(
              decoration: BoxDecoration(
                color: colours.panel, border: Border.all(color: colours.edge, width: Shapes.line), borderRadius: BorderRadius.circular(Shapes.roundPanel),
                boxShadow: [shadowOf(colours)],
              ),
              child: DefaultTextStyle(style: look.words(size: Fonts.calm, line: Fonts.line), child: Column(
                crossAxisAlignment: CrossAxisAlignment.stretch, mainAxisSize: widget.isWhole ? MainAxisSize.max : MainAxisSize.min,
                children: [_top(look), if (widget.isWhole) Expanded(child: widget.child) else Flexible(child: widget.child)],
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
      Semantics(header: true, child: Text(widget.title, style: look.words(size: Fonts.title, line: Fonts.line, weight: Fonts.strong))),
      Expanded(child: Text(
        widget.note, textAlign: TextAlign.end, maxLines: 1, overflow: TextOverflow.ellipsis,
        style: look.words(size: Fonts.calm, line: Fonts.line, colour: look.colours.soft),
      )),
      SignButton(words: widget.closeWords, sign: Signs.close, onPress: widget.onClose),
    ]),
  );
}
