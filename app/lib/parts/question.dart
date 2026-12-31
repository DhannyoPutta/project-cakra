// What has to be answered before something happens. No button has the keyboard at first, so that
// nobody says yes by pressing Enter once too often.

import 'dart:async';

import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';

import '../look/theme.dart';
import '../look/wear.dart';
import 'button.dart';
import 'marking.dart';
import 'press.dart';

class Question extends StatefulWidget {
  const Question({super.key, required this.about, required this.children, required this.acts, required this.onLeave,
    this.title, this.titled, this.isLong = false, this.what, this.onNowhere});

  /// For screen readers.
  final String about;
  final String? title;

  /// Instead of `title`, if it is more than words.
  final Widget? titled;

  /// What it is about, below each other.
  final List<Widget> children;

  /// It can be so long that the keyboard has to scroll it. Then it takes all the height that is
  /// given to it, and its buttons stand at the end.
  final bool isLong;

  /// Which question it is, if another one can take its place. That one shows from its beginning.
  final Object? what;

  /// The buttons. One of them is the main one.
  final List<Widget> acts;

  /// With Escape. This is never a yes.
  final VoidCallback onLeave;

  /// It gives the keyboard back to where it was before. This is called when that is not there any
  /// more, and the keyboard is on nothing.
  final VoidCallback? onNowhere;

  @override
  State<Question> createState() => _QuestionState();
}

bool _isOnNothing() {
  final now = FocusManager.instance.primaryFocus;
  return now == null || now is FocusScopeNode;
}

class _QuestionState extends State<Question> {
  final _focus = FocusNode(skipTraversal: true), _asked = FocusNode(), _scroll = ScrollController();
  FocusNode? _before;
  bool _isRinged = false, _hasFocus = false;

  @override
  void initState() {
    super.initState();
    // Not around words that somebody marks in it.
    _asked.addListener(() => _isRinged == _asked.hasPrimaryFocus ? null : setState(() => _isRinged = _asked.hasPrimaryFocus));
    _before = _isOnNothing() ? null : FocusManager.instance.primaryFocus;
    _focus.requestFocus();
  }

  @override
  void didUpdateWidget(Question old) {
    super.didUpdateWidget(old);
    if (old.what != widget.what && _scroll.hasClients) _scroll.jumpTo(0);
  }

  @override
  void dispose() {
    final before = _before, onNowhere = widget.onNowhere;
    WidgetsBinding.instance.addPostFrameCallback((_) {
      // Back to where one was, unless one went somewhere else.
      if (!_isOnNothing()) return;
      before != null && (before.context?.mounted ?? false) && before.canRequestFocus ? before.requestFocus() : onNowhere?.call();
    });
    _focus.dispose();
    _asked.dispose();
    _scroll.dispose();
    super.dispose();
  }

  KeyEventResult _onKey(FocusNode _, KeyEvent event) {
    if (event is! KeyDownEvent) return KeyEventResult.ignored;
    if (event.logicalKey == LogicalKeyboardKey.escape) {
      widget.onLeave();
      return KeyEventResult.handled;
    }
    // Flutter would go to the first thing of the whole window.
    if (event.logicalKey != LogicalKeyboardKey.tab || HardwareKeyboard.instance.isShiftPressed || !_focus.hasPrimaryFocus) return KeyEventResult.ignored;
    final first = _focus.traversalDescendants.firstOrNull;
    if (first == null) return KeyEventResult.ignored;
    first.requestFocus();
    return KeyEventResult.handled;
  }

  KeyEventResult _onScrollKey(FocusNode _, KeyEvent event) {
    if (event is KeyUpEvent || !_scroll.hasClients) return KeyEventResult.ignored;
    final position = _scroll.position, page = 0.9 * position.viewportDimension;
    final to = switch (event.logicalKey) {
      LogicalKeyboardKey.arrowDown => position.pixels + 40,
      LogicalKeyboardKey.arrowUp => position.pixels - 40,
      LogicalKeyboardKey.pageDown || LogicalKeyboardKey.space => position.pixels + page,
      LogicalKeyboardKey.pageUp => position.pixels - page,
      LogicalKeyboardKey.home => 0.0,
      LogicalKeyboardKey.end => position.maxScrollExtent,
      _ => null,
    };
    if (to == null) return KeyEventResult.ignored;
    position.jumpTo(to.clamp(0, position.maxScrollExtent));
    return KeyEventResult.handled;
  }

  /// Shows how much there still is to read. Nobody should allow what they could not see is there.
  Widget _isMore(Look look, Widget asked) => RawScrollbar(
    controller: _scroll, thumbVisibility: true,
    thumbColor: look.colours.tagEdge, thickness: Shapes.roundTrack, radius: const Radius.circular(Shapes.roundTrack),
    child: Padding(padding: const EdgeInsets.only(right: Gaps.m), child: asked),
  );

  @override
  Widget build(BuildContext context) {
    final look = Look.of(context), title = widget.titled ?? (widget.title == null ? null : Text(widget.title!));
    final asked = Marking(child: SingleChildScrollView(controller: _scroll, primary: false, child: InLines(child: Column(
      crossAxisAlignment: CrossAxisAlignment.stretch, mainAxisSize: MainAxisSize.min, spacing: Gaps.xs,
      children: [
        if (title != null)
          Semantics(header: true, child: DefaultTextStyle(style: look.words(size: Fonts.title, line: Fonts.line, weight: Fonts.strong), child: title)),
        ...widget.children,
      ],
    ))));
    // The name is on what has the keyboard, so it is said when the question opens.
    return Semantics(container: true, explicitChildNodes: true, label: widget.about, focusable: true, focused: _hasFocus, child: Focus(
      focusNode: _focus, onKeyEvent: _onKey, includeSemantics: false, onFocusChange: (_) => setState(() => _hasFocus = _focus.hasPrimaryFocus),
      child: Container(
        padding: const EdgeInsets.fromLTRB(Gaps.l, Gaps.m, Gaps.l, Gaps.l),
        decoration: BoxDecoration(color: look.colours.panel, borderRadius: BorderRadius.circular(Shapes.roundPanel)),
        child: DefaultTextStyle(style: look.words(size: Fonts.calm, line: Fonts.line), child: LayoutBuilder(builder: (context, room) => Column(
          crossAxisAlignment: CrossAxisAlignment.stretch, mainAxisSize: MainAxisSize.min, spacing: Gaps.l,
          children: [
            // It takes the room that is there, so that the buttons stay in sight.
            Flexible(fit: widget.isLong && room.hasTightHeight ? FlexFit.tight : FlexFit.loose, child: !widget.isLong ? asked : Focus(
              focusNode: _asked, onKeyEvent: _onScrollKey,
              child: CustomPaint(foregroundPainter: _isRinged ? RingPainter(look.colours.main, round: 0, away: -Shapes.focus) : null,
                child: _isMore(look, asked)),
            )),
            Buttons(children: widget.acts),
          ],
        ))),
      ),
    ));
  }
}

/// So long the buttons of a new question do nothing. A second click on a button that was there
/// before must not answer what nobody has read.
const _pause = Duration(milliseconds: 600);

/// Says whether `what` has been there long enough to be answered.
class Ready extends StatefulWidget {
  const Ready({super.key, required this.what, required this.builder});
  final String what;
  final Widget Function(BuildContext context, bool isReady) builder;

  @override
  State<Ready> createState() => _ReadyState();
}

class _ReadyState extends State<Ready> {
  Timer? _timer;
  String? _ready;

  @override
  void initState() {
    super.initState();
    _wait();
  }

  @override
  void didUpdateWidget(Ready old) {
    super.didUpdateWidget(old);
    if (old.what != widget.what) _wait();
  }

  void _wait() {
    _timer?.cancel();
    final what = widget.what;
    _timer = Timer(_pause, () => setState(() => _ready = what));
  }

  @override
  void dispose() {
    _timer?.cancel();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) => widget.builder(context, _ready == widget.what);
}
