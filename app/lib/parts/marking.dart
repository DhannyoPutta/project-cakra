// Words that can be marked with the mouse and copied, as in a page: with Ctrl+C, or behind the right
// button. Whatever only shows words goes into a `Marking`. Buttons and fields in it work as elsewhere.

import 'dart:async';
import 'dart:math';

import 'package:flutter/gestures.dart';
import 'package:flutter/rendering.dart';
import 'package:flutter/scheduler.dart';
import 'package:flutter/widgets.dart';

import '../look/theme.dart';
import '../look/wear.dart';
import '../system/system.dart';
import 'above.dart';
import 'menu.dart';

/// Whether what stands here is among words that can be marked.
bool isAmongWords(BuildContext context) => SelectionContainer.maybeOf(context) != null;

/// The keyboard of a `Marking`. The mouse does not bring it here while it is down on something in it that is
/// `OwnHands`.
class MarkingFocus extends FocusNode {
  MarkingFocus({super.skipTraversal});

  @override
  void requestFocus([FocusNode? node]) => node == null && OwnHands._isHeldIn(context) ? null : super.requestFocus(node);
}

class Marking extends StatefulWidget {
  const Marking({super.key, this.focus, required this.child});

  /// For what the Tab key stops at, such as a part that scrolls. Else it goes by.
  final MarkingFocus? focus;
  final Widget child;

  @override
  State<Marking> createState() => _MarkingState();
}

class _MarkingState extends State<Marking> {
  final _own = MarkingFocus(skipTraversal: true);
  MarkingFocus get _focus => widget.focus ?? _own;

  final _lines = _Lines();

  /// Since the mouse went down.
  bool _isNew = false;

  /// Where the keyboard was before somebody marked something.
  FocusNode? _before;

  @override
  void initState() {
    super.initState();
    _lines.addListener(() => _isNew = true);
    FocusManager.instance.addListener(_onFocus);
    _onFocus();
  }

  void _onFocus() {
    if (!_focus.hasFocus) _before = FocusManager.instance.primaryFocus;
  }

  /// The words go away, such as those of a toast. What had the keyboard before gets it back. Where a button among
  /// them had it, whoever hears the button says where it goes.
  @override
  void deactivate() {
    final before = _before;
    if (_focus.hasPrimaryFocus && _focus.skipTraversal) {
      // What comes in its place can want the keyboard, and gets it only after the frame.
      WidgetsBinding.instance.addPostFrameCallback((_) => scheduleMicrotask(() {
        final now = FocusManager.instance.primaryFocus;
        if ((now == null || now is FocusScopeNode) && (before?.context?.mounted ?? false)) before!.requestFocus();
      }));
    }
    super.deactivate();
  }

  @override
  void dispose() {
    FocusManager.instance.removeListener(_onFocus);
    _own.dispose();
    _lines.dispose();
    super.dispose();
  }

  /// The middle button can paste it then. Flutter marks the last letter only after this.
  void _onUp(PointerUpEvent _) => scheduleMicrotask(() {
    if (!mounted || !_isNew) return;
    if (_lines.getSelectedContent() case final all? when all.plainText.isNotEmpty) system.keepMarked(all.plainText);
  });

  @override
  Widget build(BuildContext context) => isAmongWords(context) ? InLines(child: widget.child) : DefaultSelectionStyle(
    selectionColor: Look.of(context).colours.main.withValues(alpha: 0.4), mouseCursor: SystemMouseCursors.text,
    child: Listener(onPointerDown: (_) => _isNew = false, onPointerUp: _onUp, child: SelectableRegion(
      focusNode: _focus, selectionControls: _controls, contextMenuBuilder: (_, region) => _TextMenu(region),
      child: SelectionContainer(delegate: _lines, child: widget.child),
    )),
  );
}

/// Without handles, and with our own menu. Flutter shows that only for controls of this kind.
class _Controls extends EmptyTextSelectionControls with TextSelectionHandleControls {}

final _controls = _Controls();

/// Words among those that can be marked are copied line by line, as they stand. Whatever scrolls in a `Marking`
/// needs one of its own.
class InLines extends StatefulWidget {
  const InLines({super.key, required this.child});
  final Widget child;

  @override
  State<InLines> createState() => _InLinesState();
}

class _InLinesState extends State<InLines> {
  final _lines = _Lines();

  @override
  void dispose() {
    _lines.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) => isAmongWords(context) ? SelectionContainer(delegate: _lines, child: widget.child) : widget.child;
}

/// Flutter copies all texts without anything between them. Here what stands below begins a new line, and what
/// stands beside is a word of its own.
class _Lines extends StaticSelectionContainerDelegate {
  _Lines() {
    addListener(_askForFrame);
  }

  /// Words tell what is around them that they are there, and that waits for the next frame. Flutter does not ask for
  /// one, so on a screen that stands still nothing could be marked at first.
  static void _askForFrame() {
    if (SchedulerBinding.instance.schedulerPhase == SchedulerPhase.idle) SchedulerBinding.instance.ensureVisualUpdate();
  }

  @override
  void add(Selectable selectable) {
    super.add(selectable);
    _askForFrame();
  }

  @override
  SelectedContent? getSelectedContent() {
    final all = StringBuffer();
    Rect? before;
    for (final one in selectables) {
      final text = one.getSelectedContent()?.plainText;
      if (text == null || text.isEmpty) continue;
      final boxes = one.boundingBoxes, box = boxes.isEmpty ? Rect.zero : boxes.reduce((a, b) => a.expandToInclude(b));
      final at = MatrixUtils.transformRect(one.getTransformTo(null), box);
      if (before != null) all.write(at.center.dy > before.bottom || at.top > before.center.dy ? '\n' : ' ');
      all.write(text.replaceAll(_apart, ''));
      before = at;
    }
    return before == null ? null : SelectedContent(plainText: '$all');
  }

  /// They only keep letters from right to left within their words (`apart` in `pieces.dart`).
  static final _apart = RegExp('[\u2066\u2069]');
}

/// Something among words with hands of its own, such as a field or a chart. Nothing of it is marked with them, and
/// the keyboard stays in it.
class OwnHands extends StatelessWidget {
  const OwnHands({super.key, this.isDragged = false, this.hasWords = false, required this.child});

  /// It hears the mouse itself, without Flutter's gestures. Then nobody else gets it.
  final bool isDragged;

  /// What it says can be marked all the same, such as a table with a chosen cell.
  final bool hasWords;
  final Widget child;

  /// The one that the mouse is down on.
  static BuildContext? _held;

  static bool _isHeldIn(BuildContext? around) {
    bool isIn = false;
    if (_held?.mounted ?? false) {
      _held!.visitAncestorElements((one) => !(isIn = one == around));
    }
    return isIn;
  }

  /// Whoever hears the mouse can be told after this one that it was let go.
  static void _onUp(PointerEvent _) => scheduleMicrotask(() => _held = null);

  @override
  Widget build(BuildContext context) => !isAmongWords(context) ? child : Listener(
    onPointerDown: (_) => _held = context, onPointerUp: _onUp, onPointerCancel: _onUp,
    child: hasWords ? child : SelectionContainer.disabled(child: !isDragged ? child : RawGestureDetector(
      excludeFromSemantics: true,
      gestures: {EagerGestureRecognizer: GestureRecognizerFactoryWithHandlers<EagerGestureRecognizer>(
        () => EagerGestureRecognizer(supportedDevices: const {PointerDeviceKind.mouse}, allowedButtonsFilter: (buttons) => buttons == kPrimaryButton), (_) {},
      )},
      child: child,
    )),
  );
}

/// A press on something among words. There it belongs to that from the beginning, or a hand that moves a bit would
/// mark words instead.
class Tapped extends StatelessWidget {
  const Tapped({super.key, required this.onTap, this.onTapDown, this.onTapUp, this.onTapCancel, required this.child});
  final VoidCallback? onTap, onTapCancel;
  final GestureTapDownCallback? onTapDown;
  final GestureTapUpCallback? onTapUp;
  final Widget child;

  @override
  Widget build(BuildContext context) {
    final isAmong = isAmongWords(context);
    return RawGestureDetector(
      behavior: HitTestBehavior.opaque, excludeFromSemantics: true,
      gestures: {_Tap: GestureRecognizerFactoryWithHandlers<_Tap>(_Tap.new, (tap) => tap
        ..isAmong = isAmong
        ..onTap = onTap
        ..onTapDown = onTapDown
        ..onTapUp = onTapUp
        ..onTapCancel = onTapCancel)},
      child: child,
    );
  }
}

class _Tap extends TapGestureRecognizer {
  bool isAmong = false;

  @override
  void addAllowedPointer(PointerDownEvent event) {
    super.addAllowedPointer(event);
    if (isAmong && event.kind == PointerDeviceKind.mouse) resolve(GestureDisposition.accepted);
  }
}

/// Behind the right button.
class _TextMenu extends StatefulWidget {
  const _TextMenu(this.region);
  final SelectableRegionState region;

  @override
  State<_TextMenu> createState() => _TextMenuState();
}

class _TextMenuState extends State<_TextMenu> {
  /// What the mouse is on has a menu of its own.
  late final _isNone = OwnHands._isHeldIn(widget.region.context);

  @override
  Widget build(BuildContext context) {
    if (_isNone) return const SizedBox();
    const words = {ContextMenuButtonType.copy: 'Copy', ContextMenuButtonType.selectAll: 'Select all'};
    final region = widget.region;
    return CustomSingleChildLayout(
      delegate: _AtPoint(region.contextMenuAnchors.primaryAnchor),
      child: Raised(child: Padding(padding: const EdgeInsets.all(Gaps.xs), child: IntrinsicWidth(child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch, mainAxisSize: MainAxisSize.min,
        children: [
          for (final item in region.contextMenuButtonItems)
            if (words[item.type] case final words?) Item(words, onPress: () => item.onPressed?.call()),
        ],
      )))),
    );
  }
}

class _AtPoint extends SingleChildLayoutDelegate {
  _AtPoint(this.at);
  final Offset at;

  @override
  BoxConstraints getConstraintsForChild(BoxConstraints room) => room.loosen();

  @override
  Offset getPositionForChild(Size room, Size own) =>
      Offset(at.dx.clamp(0, max(0, room.width - own.width)), at.dy.clamp(0, max(0, room.height - own.height)));

  @override
  bool shouldRelayout(_AtPoint old) => old.at != at;
}
