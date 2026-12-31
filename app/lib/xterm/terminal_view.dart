import 'dart:async';
import 'dart:math' show max;

import 'package:flutter/foundation.dart';
import 'package:flutter/gestures.dart';
import 'package:flutter/rendering.dart' show ViewportOffset;
import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';
import 'package:cakrawala_app/look/colours.dart';
import 'package:cakrawala_app/look/wear.dart';
import 'package:cakrawala_app/parts/edit_menu.dart';
import 'package:cakrawala_app/parts/finding.dart';
import 'package:cakrawala_app/parts/menu.dart';
import 'package:cakrawala_app/xterm/core/buffer/cell_offset.dart';
import 'package:cakrawala_app/xterm/core/buffer/range_line.dart';
import 'package:cakrawala_app/xterm/core/mouse.dart';
import 'package:cakrawala_app/xterm/terminal.dart';
import 'package:cakrawala_app/xterm/ui/controller.dart';
import 'package:cakrawala_app/xterm/ui/custom_text_edit.dart';
import 'package:cakrawala_app/xterm/ui/painter.dart';
import 'package:cakrawala_app/xterm/ui/render.dart';

/// Shows a terminal and gives it the keyboard and the mouse. It is as large as its place, and tells the terminal how much has room there.
class TerminalView extends StatefulWidget {
  const TerminalView(this.terminal, {super.key, this.controller, this.focusNode, this.autofocus = false, this.onKeyEvent, this.label});

  final Terminal terminal;
  final TerminalController? controller;
  final FocusNode? focusNode;
  final bool autofocus;

  /// Sees each key before the terminal does.
  final FocusOnKeyEventCallback? onKeyEvent;

  /// For a screen reader.
  final String? label;

  @override
  State<TerminalView> createState() => _TerminalViewState();
}

/// While the edge of the panel is dragged, the size changes all the time.
const _quiet = Duration(milliseconds: 80);

/// Room for the bar at the right, as on every terminal.
const _barWidth = 14.0;

class _TerminalViewState extends State<TerminalView> implements Searched {
  final _editKey = GlobalKey<CustomTextEditState>();
  final _screenKey = GlobalKey();
  final _scroll = ScrollController();
  late final _ownNode = FocusNode();
  late final _ownController = TerminalController(widget.terminal);
  TerminalPainter? _painter;
  String? _composing;
  bool _isOver = false;

  FocusNode get _node => widget.focusNode ?? _ownNode;
  TerminalController get _controller => widget.controller ?? _ownController;
  RenderTerminal get _screen => _screenKey.currentContext!.findRenderObject()! as RenderTerminal;

  @override
  void initState() {
    super.initState();
    _isTaking = _takesWheel;
    widget.terminal.addListener(_onTerminalChange);
    _node.addListener(_onFocusChange);
    _finding = Finding.maybeOf(context)?..changed();
  }

  // Looking for words.

  FindingState? _finding;

  @override
  int findAll(String words) {
    if (words.isEmpty) {
      if (_controller.places.isNotEmpty) _controller.forgetPlaces();
      return 0;
    }
    _controller.findAll(RegExp(RegExp.escape(words), caseSensitive: false, unicode: true));
    return _controller.places.length;
  }

  @override
  void lookAt(int? place) {
    _controller.lookAt(place);
    if (place == null) return;
    // Not below the field of the search, which lies on the first lines.
    final line = _controller.places[place].begin.y - widget.terminal.buffer.lines.dropped, by = line - _screen.topLine;
    if (by < 3 || by >= _screen.rows) _scrollBy(by - _screen.rows ~/ 2);
  }

  /// What came last is what somebody mostly looks for.
  @override
  int get next => max(0, _controller.places.length - 1);

  @override
  String? get chosen => switch (_controller.selection) { final range? => widget.terminal.buffer.getText(range), _ => null };

  @override
  void goThere() => _node.requestFocus();

  @override
  void didUpdateWidget(TerminalView old) {
    super.didUpdateWidget(old);
    assert(old.terminal == widget.terminal && old.controller == widget.controller, 'Another terminal needs another key.');
    if (old.focusNode != widget.focusNode) {
      (old.focusNode ?? _ownNode).removeListener(_onFocusChange);
      _node.addListener(_onFocusChange);
    }
  }

  @override
  void didChangeDependencies() {
    super.didChangeDependencies();
    final old = _painter, colours = Look.of(context).theme.terminal, ratio = MediaQuery.devicePixelRatioOf(context);
    if (old != null && old.colours == colours && old.ratio == ratio) return;
    _painter = TerminalPainter(colours, ratio);
    old?.dispose();
  }

  @override
  void dispose() {
    _finding?.changed();
    _controller
      ..places = const []
      ..place = null;
    widget.terminal.removeListener(_onTerminalChange);
    _node.removeListener(_onFocusChange);
    _resizing?.cancel();
    _dragging?.cancel();
    _clicking?.cancel();
    _scroll.dispose();
    _ownNode.dispose();
    if (widget.controller == null) _ownController.dispose();
    _painter?.dispose();
    super.dispose();
  }

  // The size.

  bool _isFitted = false;
  (int, int)? _fit;
  Timer? _resizing;

  void _onFit(int columns, int rows) {
    // Nobody reads more, and each cell needs room in the memory.
    final fit = (columns.clamp(2, 1000), rows.clamp(1, 1000));
    if (_isFitted && fit == _fit) return;
    _fit = fit;
    _resizing?.cancel();
    if (!_isFitted) {
      _isFitted = true;
      widget.terminal.resize(fit.$1, fit.$2);
      return;
    }
    _resizing = Timer(_quiet, () {
      widget.terminal.resize(fit.$1, fit.$2);
      _screen.markNeedsLayout();
    });
  }

  // What the program wants to have.

  /// Whether the wheel is for the program and not for the lines above.
  bool get _takesWheel => widget.terminal.mouseMode != MouseMode.none && widget.terminal.mouseMode != MouseMode.clicks || widget.terminal.isUsingAltBuffer;
  bool _isTaking = false;

  void _onTerminalChange() {
    if (_isTaking != _takesWheel) setState(() => _isTaking = _takesWheel);
    _finding?.changed(later: const Duration(milliseconds: 200));
    _placeInput();
  }

  void _onFocusChange() {
    widget.terminal.focusInput(isFocused: _node.hasFocus);
    if (_node.hasFocus) _placeInput();
  }

  bool _isPlacing = false;

  void _placeInput() {
    if (_isPlacing || !_node.hasFocus) return;
    _isPlacing = true;
    WidgetsBinding.instance.addPostFrameCallback((_) {
      _isPlacing = false;
      if (mounted) _editKey.currentState?.setEditableRect(_screen.size, _screen.getTransformTo(null), _screen.cursorRect);
    });
  }

  void _toEnd() {
    if (_scroll.hasClients) _scroll.jumpTo(_scroll.position.maxScrollExtent);
  }

  final _menu = GlobalKey<EditMenuState>();

  List<Act> get _acts => [
    Act('Copy', isOff: _controller.selection == null, onPick: _controller.copy),
    Act('Paste', onPick: _controller.paste),
    Act('Select all', isApart: true, onPick: _controller.selectAll),
  ];

  KeyEventResult _onKey(FocusNode node, KeyEvent event) {
    if (_menu.currentState!.onKey(event)) return KeyEventResult.handled;
    final own = widget.onKeyEvent?.call(node, event);
    if (own != null && own != KeyEventResult.ignored) return own;
    if (event is KeyUpEvent) return KeyEventResult.ignored;
    final keys = HardwareKeyboard.instance, key = event.logicalKey, isMac = defaultTargetPlatform == TargetPlatform.macOS;
    final shift = keys.isShiftPressed, alt = keys.isAltPressed, ctrl = keys.isControlPressed, meta = keys.isMetaPressed;
    final hasOwn = isMac ? meta && !ctrl && !alt : ctrl && shift && !alt && !meta;
    // For the search around it.
    if (hasOwn && key == LogicalKeyboardKey.keyF) return KeyEventResult.ignored;
    if (key == LogicalKeyboardKey.contextMenu) {
      _menu.currentState!.open(MatrixUtils.transformPoint(_screen.getTransformTo(null), _screen.cursorRect.bottomLeft));
    } else if (hasOwn && key == LogicalKeyboardKey.keyC || !isMac && ctrl && !shift && key == LogicalKeyboardKey.insert) {
      unawaited(_controller.copy());
    } else if (hasOwn && key == LogicalKeyboardKey.keyV || !isMac && shift && !ctrl && key == LogicalKeyboardKey.insert) {
      unawaited(_controller.paste());
    } else if (isMac && hasOwn && key == LogicalKeyboardKey.keyA) {
      _controller.selectAll();
    } else if (shift && !_isTaking && (key == LogicalKeyboardKey.pageUp || key == LogicalKeyboardKey.pageDown)) {
      _scrollBy(key == LogicalKeyboardKey.pageUp ? 1 - _screen.rows : _screen.rows - 1);
    } else if (widget.terminal.keyInput(key, character: event.character, shift: shift, alt: alt, ctrl: ctrl, meta: meta, isMac: isMac)) {
      _controller.clearSelection();
      _toEnd();
    } else {
      return KeyEventResult.ignored;
    }
    return KeyEventResult.handled;
  }

  static final _break = RegExp('[\r\n]');

  void _onInsert(String text) {
    _menu.currentState?.close();
    if (text.length > 1 && text.contains(_break)) return _controller.give(text);
    _controller.clearSelection();
    widget.terminal.textInput(text);
    _toEnd();
  }

  void _scrollBy(int lines) {
    final position = _scroll.position;
    _scroll.jumpTo((position.pixels + lines * _screen.cellSize.height).clamp(0, position.maxScrollExtent));
  }

  // The mouse.

  int _clicks = 0;
  Timer? _clicking;
  Offset _lastPlace = Offset.zero;

  /// What was under the mouse when the button went down. Dragging adds to it.
  BufferRangeLine? _base;
  Offset _drag = Offset.zero;
  Timer? _dragging;

  /// The button that a program was told of.
  TerminalMouseButton _held = TerminalMouseButton.none;
  (int, int)? _told;

  BufferRangeLine _rangeAt(Offset point) {
    final buffer = widget.terminal.buffer;
    if (_clicks == 2) {
      final (x, y) = _screen.placeAt(point);
      return buffer.wordAt(x, y);
    }
    final (x, y) = _screen.placeAt(point, isEdge: true);
    return _clicks > 2 ? buffer.lineAt(y) : BufferRangeLine(CellOffset(x, y), CellOffset(x, y));
  }

  bool _tell(PointerEvent event, TerminalMouseButton button, TerminalMouseAction action) {
    final keys = HardwareKeyboard.instance;
    final (x, line) = _screen.placeAt(event.localPosition);
    final y = line - _screen.topLine;
    if (action == TerminalMouseAction.move && _told == (x, y)) return true;
    _told = (x, y);
    return widget.terminal.mouseInput(button, action, x, y, shift: keys.isShiftPressed, alt: keys.isAltPressed, ctrl: keys.isControlPressed);
  }

  void _onDown(PointerDownEvent event) {
    _node.requestFocus();
    // Shift is for those who want to select something that a program would take.
    if (!HardwareKeyboard.instance.isShiftPressed) {
      final button = event.buttons & kSecondaryButton != 0 ? TerminalMouseButton.right : event.buttons & kMiddleMouseButton != 0 ? TerminalMouseButton.middle : TerminalMouseButton.left;
      if (_tell(event, button, TerminalMouseAction.down)) {
        _held = button;
        return;
      }
    }
    if (event.buttons == kSecondaryButton) return _menu.currentState!.open(event.position);
    if (event.buttons == kMiddleMouseButton) return unawaited(_controller.pasteMarked());
    if (event.kind == PointerDeviceKind.touch || event.buttons != kPrimaryButton) return;
    final isAgain = _clicking?.isActive == true && (event.position - _lastPlace).distance < kDoubleTapSlop / 10;
    _clicks = isAgain ? _clicks % 3 + 1 : 1;
    _clicking?.cancel();
    _clicking = Timer(const Duration(milliseconds: 500), () {});
    _lastPlace = event.position;
    final old = _controller.selection;
    if (HardwareKeyboard.instance.isShiftPressed && old != null && _clicks == 1) {
      final here = _rangeAt(event.localPosition).begin;
      _base = here.compareTo(old.begin) <= 0 ? BufferRangeLine(old.end, old.end) : BufferRangeLine(old.begin, old.begin);
      return _dragTo(event.localPosition);
    }
    _base = _rangeAt(event.localPosition);
    _base!.isEmpty ? _controller.clearSelection() : _controller.select(_base!);
  }

  void _onMove(PointerMoveEvent event) {
    if (_held != TerminalMouseButton.none) {
      _tell(event, _held, TerminalMouseAction.move);
    } else if (_base != null) {
      _dragTo(event.localPosition);
    }
  }

  void _dragTo(Offset point) {
    _drag = point;
    _controller.select(_base!.merge(_rangeAt(point)));
    final past = point.dy < 0 ? -1 : point.dy > _screen.size.height ? 1 : 0;
    if (past == 0) {
      _dragging?.cancel();
      _dragging = null;
    } else {
      _dragging ??= Timer.periodic(const Duration(milliseconds: 50), (_) {
        final by = _drag.dy < 0 ? _drag.dy : _drag.dy - _screen.size.height;
        _scrollBy((by / _screen.cellSize.height).clamp(-15, 15).truncate() + by.sign.toInt());
        _controller.select(_base!.merge(_rangeAt(_drag)));
      });
    }
  }

  void _onUp(PointerEvent event) {
    if (_held != TerminalMouseButton.none) _tell(event, _held, TerminalMouseAction.up);
    _held = TerminalMouseButton.none;
    if (_base != null) _controller.keep();
    _base = null;
    _dragging?.cancel();
    _dragging = null;
  }

  double _wheel = 0;

  void _onWheel(Offset point, double by) {
    _wheel += by / _screen.cellSize.height;
    final lines = _wheel.truncate();
    _wheel -= lines;
    if (lines == 0) return;
    final (x, line) = _screen.placeAt(point);
    final isUp = lines < 0;
    if (widget.terminal.mouseInput(isUp ? TerminalMouseButton.wheelUp : TerminalMouseButton.wheelDown, TerminalMouseAction.down, x, line - _screen.topLine)) return;
    for (int i = 0; i < lines.abs(); i++) {
      widget.terminal.wheelInput(isUp: isUp);
    }
  }

  @override
  Widget build(BuildContext context) {
    final colours = _painter!.colours;
    final screen = Listener(
      onPointerDown: _onDown,
      onPointerMove: _onMove,
      onPointerUp: _onUp,
      onPointerCancel: _onUp,
      onPointerHover: (event) => widget.terminal.mouseMode == MouseMode.moves ? _tell(event, TerminalMouseButton.none, TerminalMouseAction.move) : null,
      onPointerSignal: (event) {
        if (!_isTaking || event is! PointerScrollEvent) return;
        GestureBinding.instance.pointerSignalResolver.register(event, (_) => _onWheel(event.localPosition, event.scrollDelta.dy));
      },
      onPointerPanZoomUpdate: (event) => _isTaking ? _onWheel(event.localPosition, -event.localPanDelta.dy) : null,
      child: Scrollable(
        controller: _scroll,
        physics: _isTaking ? const NeverScrollableScrollPhysics() : const ClampingScrollPhysics(),
        viewportBuilder: (context, offset) => _Screen(
          key: _screenKey, terminal: widget.terminal, controller: _controller, offset: offset, focusNode: _node, painter: _painter!, composingText: _composing, onFit: _onFit,
          look: Look.of(context).colours,
        ),
      ),
    );
    return Semantics(
      container: true,
      textField: true,
      multiline: true,
      label: widget.label,
      onTap: _node.requestFocus,
      child: CustomTextEdit(
        key: _editKey,
        focusNode: _node,
        autofocus: widget.autofocus,
        onInsert: _onInsert,
        onComposing: (text) => text == _composing ? null : setState(() => _composing = text),
        onEnter: () => _onInsert('\r'),
        onKeyEvent: _onKey,
        child: EditMenu(key: _menu, opener: _node, acts: () => _acts, child: MouseRegion(
          cursor: SystemMouseCursors.text,
          onEnter: (_) => setState(() => _isOver = true),
          onExit: (_) => setState(() => _isOver = false),
          child: ScrollConfiguration(
            behavior: const _Plain(),
            child: RawScrollbar(
              controller: _scroll, thumbVisibility: _isOver, thickness: _barWidth, minThumbLength: 20, thumbColor: colours.foreground.withValues(alpha: 0.2),
              child: ColoredBox(color: colours.background, child: Padding(padding: const EdgeInsets.only(right: _barWidth), child: screen)),
            ),
          ),
        )),
      ),
    );
  }
}

/// Without a bar of its own and without a glow.
class _Plain extends ScrollBehavior {
  const _Plain();

  @override
  Widget buildScrollbar(BuildContext context, Widget child, ScrollableDetails details) => child;

  @override
  Widget buildOverscrollIndicator(BuildContext context, Widget child, ScrollableDetails details) => child;
}

class _Screen extends LeafRenderObjectWidget {
  const _Screen({super.key, required this.terminal, required this.controller, required this.offset, required this.focusNode, required this.painter, required this.composingText, required this.onFit, required this.look});

  final Colours look;
  final Terminal terminal;
  final TerminalController controller;
  final ViewportOffset offset;
  final FocusNode focusNode;
  final TerminalPainter painter;
  final String? composingText;
  final void Function(int columns, int rows) onFit;

  @override
  RenderTerminal createRenderObject(BuildContext context) =>
      RenderTerminal(terminal: terminal, controller: controller, offset: offset, focusNode: focusNode, painter: painter, composingText: composingText, onFit: onFit, look: look);

  @override
  void updateRenderObject(BuildContext context, RenderTerminal screen) => screen
    ..offset = offset
    ..look = look
    ..focusNode = focusNode
    ..painter = painter
    ..composingText = composingText;
}
