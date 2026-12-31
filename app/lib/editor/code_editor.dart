// The editor: it gives the lines the keyboard, the mouse and what the system puts together, such as Chinese.

import 'dart:async';

import 'package:flutter/foundation.dart';
import 'package:flutter/gestures.dart';
import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';

import '../look/wear.dart';
import '../parts/edit_menu.dart';
import '../parts/finding.dart';
import '../parts/menu.dart';
import '../system/system.dart';
import 'code_line.dart';
import 'controller.dart';
import 'field.dart';
import 'keys.dart';
import 'unseen.dart';

class CodeEditor extends StatefulWidget {
  const CodeEditor({
    super.key, required this.controller, this.focusNode, this.label, this.marked = const {}, this.back, this.isReadOnly = false, this.wraps = false, this.isAsTall = false,
    this.autofocus = false, this.onChanged, this.onSave, this.onRun,
  });

  /// The text, the cursor and what can be taken back. It can be kept while the editor does not show.
  final CodeLineEditingController controller;
  final FocusNode? focusNode;

  /// For a screen reader. Without it, the name of the file and how to leave.
  final String? label;

  /// Lines that differ from others, counted from 0.
  final Set<int> marked;

  /// What is behind it. Without it, that is the panel.
  final Color? back;
  final bool isReadOnly;

  /// Long lines go on below. Only to look at, not to write.
  final bool wraps;

  /// As high as its lines, and not as its place.
  final bool isAsTall;
  final bool autofocus;
  final ValueChanged<String>? onChanged;

  /// Ctrl-S, or somebody goes somewhere else.
  final VoidCallback? onSave;

  /// Ctrl-Enter, where the lines can be run from here.
  final VoidCallback? onRun;

  @override
  State<CodeEditor> createState() => _CodeEditorState();
}

/// How long the cursor shows until it goes, and the other way round.
const _blink = Duration(milliseconds: 500);

/// After Escape, Tab leaves the editor for so long.
const _leaving = Duration(seconds: 2);

/// What was copied without a choice, so it was a whole line.
String? _copiedLine;

/// Wins at once, so that nobody else hears of the pointer.
class _Alone extends GestureArenaMember {
  @override
  void acceptGesture(int pointer) {}

  @override
  void rejectGesture(int pointer) {}
}

class _CodeEditorState extends State<CodeEditor> implements DeltaTextInputClient, Searched {
  final _fieldKey = GlobalKey();
  FocusNode? _own;
  FocusNode get _focus => widget.focusNode ?? (_own ??= FocusNode());
  late final _down = ScrollController(initialScrollOffset: widget.controller.top), _across = ScrollController();
  late final _moves = Listenable.merge([_code, _down, _across]);
  Ink? _ink;
  bool _hasFocus = false;
  Timer? _blinking, _escaped;

  CodeLineEditingController get _code => widget.controller;
  RenderCodeField get _field => _fieldKey.currentContext!.findRenderObject()! as RenderCodeField;
  static bool get _isMac => defaultTargetPlatform == TargetPlatform.macOS;

  @override
  void initState() {
    super.initState();
    _code.addListener(_onChange);
    _edits = _code.edits;
    _focus.addListener(_onFocus);
    _finding = Finding.maybeOf(context)?..changed();
  }

  @override
  void didUpdateWidget(CodeEditor old) {
    super.didUpdateWidget(old);
    assert(old.controller == widget.controller, 'Another text needs another key.');
    if (old.focusNode == widget.focusNode) return;
    (old.focusNode ?? _own)?.removeListener(_onFocus);
    _focus.addListener(_onFocus);
    _onFocus();
  }

  @override
  void didChangeDependencies() {
    super.didChangeDependencies();
    final look = Look.of(context), old = _ink;
    if (old?.look == look) return;
    _ink = Ink(look);
    old?.dispose();
  }

  @override
  void deactivate() {
    if (_down.hasClients) _code.top = _down.offset;
    _finding?.changed();
    super.deactivate();
  }

  @override
  void dispose() {
    _code
      ..removeListener(_onChange)
      // It can live longer, and the search does not.
      ..places = const []
      ..place = null;
    _focus.removeListener(_onFocus);
    _close();
    _blinking?.cancel();
    _escaped?.cancel();
    _dragging?.cancel();
    _clicking?.cancel();
    _own?.dispose();
    _down.dispose();
    _across.dispose();
    _ink?.dispose();
    super.dispose();
  }

  void _onFocus() {
    if (_focus.hasFocus == _hasFocus) return;
    setState(() => _hasFocus = _focus.hasFocus);
    _startBlink();
    if (_hasFocus) {
      _open();
    } else {
      _close();
      widget.onSave?.call();
    }
  }

  /// The cursor shows at once after each key.
  void _startBlink() {
    _blinking?.cancel();
    _blinking = null;
    _isOn = true;
    if (_fieldKey.currentContext != null) _field.isOn = true;
    if (_hasFocus && !widget.isReadOnly) _blinking = Timer.periodic(_blink, (_) => _field.isOn = _isOn = !_isOn);
  }

  bool _isOn = true;
  int _edits = 0;

  void _onChange() {
    _startBlink();
    _tellSystem();
    if (!identical(_lines, _code.lines)) {
      _lines = _code.lines;
      _finding?.changed();
    }
    if (_edits != _code.edits) {
      _edits = _code.edits;
      widget.onChanged?.call(_code.text);
    }
  }

  // Looking for words.

  FindingState? _finding;
  late List<CodeLine> _lines = _code.lines;

  @override
  int findAll(String words) {
    if (words.isEmpty && _code.places.isEmpty) return 0;
    final all = <CodeLineSelection>[];
    for (final (y, line) in _code.lines.indexed) {
      if (all.length >= mostPlaces) break;
      for (final (:from, :to) in placesOf(line.text, words)) {
        all.add(CodeLineSelection(base: CodeLinePosition(index: y, offset: from), extent: CodeLinePosition(index: y, offset: to)));
      }
    }
    _code.find(all);
    return all.length;
  }

  @override
  void lookAt(int? place) {
    _code.lookAt(place);
    if (place == null || !widget.isAsTall) return;
    WidgetsBinding.instance.addPostFrameCallback((_) {
      if (mounted && place < _code.places.length) _field.showOnScreen(rect: _field.rectOf(_code.places[place]).inflate(2 * lineHeight));
    });
  }

  @override
  int get next {
    final at = _code.places.indexWhere((one) => one.start.compareTo(_code.selection.start) >= 0);
    return at < 0 ? _code.places.length : at;
  }

  @override
  String? get chosen => _code.selectedText;

  @override
  void goThere() {
    if (_code.place case final at?) _code.select(_code.places[at]);
    _focus.requestFocus();
  }

  // What the system puts together. It knows only the line of the cursor.

  TextInputConnection? _connection;
  TextEditingValue _known = TextEditingValue.empty;

  TextEditingValue get _value {
    final (:base, :extent) = (base: _code.selection.base, extent: _code.selection.extent);
    // Over several lines, whatever comes takes the place of them.
    if (base.index != extent.index) return const TextEditingValue(selection: TextSelection.collapsed(offset: 0));
    return TextEditingValue(
      text: _code.lines[extent.index].text, selection: TextSelection(baseOffset: base.offset, extentOffset: extent.offset), composing: _code.composing,
    );
  }

  void _open() {
    if (widget.isReadOnly || _connection?.attached == true) return;
    _known = _value;
    _connection = TextInput.attach(this, TextInputConfiguration(
      viewId: View.of(context).viewId, inputType: TextInputType.multiline, inputAction: TextInputAction.newline, enableDeltaModel: true, autocorrect: false,
      enableSuggestions: false, enableIMEPersonalizedLearning: false, smartDashesType: SmartDashesType.disabled, smartQuotesType: SmartQuotesType.disabled,
    ))
      ..show()
      ..setEditingState(_known);
    _placeInput();
  }

  void _close() {
    if (_connection?.attached == true) _connection!.close();
    _connection = null;
    if (_code.composing.isValid) _code.composing = TextRange.empty;
  }

  bool _isTelling = true;

  void _tellSystem() {
    if (_connection?.attached != true) return;
    _placeInput();
    final value = _value;
    if (!_isTelling || value == _known) return;
    _connection!.setEditingState(_known = value);
  }

  bool _isPlacing = false;

  /// Where the window of an input program belongs.
  void _placeInput() {
    if (_isPlacing) return;
    _isPlacing = true;
    WidgetsBinding.instance.addPostFrameCallback((_) {
      _isPlacing = false;
      if (!mounted) return;
      final field = _field, caret = field.caretAt(_code.selection.extent);
      if (_connection?.attached == true) {
        _connection!
          ..setEditableSizeAndTransform(field.size, field.getTransformTo(null))
          ..setComposingRect(caret)
          ..setCaretRect(caret);
      }
      // What is around it scrolls too, if it does not scroll itself.
      if (widget.isAsTall && _hasFocus && _seenMoves != _code.moves) field.showOnScreen(rect: caret.inflate(lineHeight / 2));
      _seenMoves = _code.moves;
    });
  }

  int _seenMoves = 0;

  @override
  TextEditingValue get currentTextEditingValue => _known;

  @override
  AutofillScope? get currentAutofillScope => null;

  /// `at` is where the cursor is then. An input program can have it before or inside of what it puts together,
  /// and Flutter on Linux forgets that there is something as soon as it hears of another place from here.
  void _take(int from, int to, String text, TextRange composing, TextSelection at) {
    final selection = _code.selection, isMany = selection.start.index != selection.end.index, index = selection.start.index;
    final (start, end) = isMany ? (selection.start, selection.end) : (CodeLinePosition(index: index, offset: from), CodeLinePosition(index: index, offset: to));
    final wasComposing = _code.composing.isValid, isComposing = composing.isValid && !composing.isCollapsed, by = isMany ? start.offset : 0;
    _code.replace(
      start, end, text, kind: isComposing || wasComposing ? 'compose' : text.isEmpty ? 'delete' : 'type',
      composing: isComposing ? TextRange(start: composing.start + by, end: composing.end + by) : TextRange.empty,
      select: isComposing && at.isValid
          ? CodeLineSelection(base: CodeLinePosition(index: index, offset: at.baseOffset + by), extent: CodeLinePosition(index: index, offset: at.extentOffset + by)) : null,
    );
  }

  @override
  void updateEditingValueWithDeltas(List<TextEditingDelta> deltas) {
    // It hears once of all of them.
    _isTelling = false;
    for (final delta in deltas) {
      final isStale = delta.oldText != _value.text;
      switch (delta) {
        case TextEditingDeltaInsertion(:final insertionOffset, :final textInserted, :final composing, :final selection):
          // The last key came before the system knew about the line.
          isStale ? _code.replace(_code.selection.start, _code.selection.end, textInserted, kind: 'type') : _take(insertionOffset, insertionOffset, textInserted, composing, selection);
        case TextEditingDeltaDeletion(:final deletedRange, :final composing, :final selection):
          if (!isStale) _take(deletedRange.start, deletedRange.end, '', composing, selection);
        case TextEditingDeltaReplacement(:final replacedRange, :final replacementText, :final composing, :final selection):
          if (!isStale) _take(replacedRange.start, replacedRange.end, replacementText, composing, selection);
        case TextEditingDeltaNonTextUpdate(:final selection, :final composing):
          if (!isStale && selection.isValid && _code.selection.start.index == _code.selection.end.index) _takeSelection(selection, composing);
      }
      _known = delta.apply(_known);
    }
    _code.settleLine();
    _isTelling = true;
    _tellSystem();
  }

  void _takeSelection(TextSelection selection, TextRange composing) {
    final index = _code.selection.extent.index;
    final next = CodeLineSelection(base: CodeLinePosition(index: index, offset: selection.baseOffset), extent: CodeLinePosition(index: index, offset: selection.extentOffset));
    if (next != _code.selection) _code.select(next);
    _code.composing = composing;
  }

  /// The same without its steps, as some systems and tests say it.
  @override
  void updateEditingValue(TextEditingValue value) {
    final old = _value.text, now = value.text;
    int start = 0, end = old.length, last = now.length;
    while (start < end && start < last && old.codeUnitAt(start) == now.codeUnitAt(start)) {
      start++;
    }
    while (end > start && last > start && old.codeUnitAt(end - 1) == now.codeUnitAt(last - 1)) {
      end--;
      last--;
    }
    _isTelling = false;
    if (old != now) _take(start, end, now.substring(start, last), value.composing, value.selection);
    _known = value;
    _code.settleLine();
    _isTelling = true;
    _tellSystem();
  }

  @override
  void performAction(TextInputAction action) => _code.newLine();

  /// What a Mac calls the keys that the app did not take.
  @override
  void performSelector(String selectorName) {}

  @override
  void connectionClosed() => _connection = null;

  @override
  void updateFloatingCursor(RawFloatingCursorPoint point) {}

  @override
  void showAutocorrectionPromptRect(int start, int end) {}

  @override
  void performPrivateCommand(String action, Map<String, dynamic> data) {}

  @override
  void insertTextPlaceholder(Size size) {}

  @override
  void removeTextPlaceholder() {}

  @override
  void showToolbar() {}

  @override
  void insertContent(KeyboardInsertedContent content) {}

  @override
  void didChangeInputControl(TextInputControl? oldControl, TextInputControl? newControl) {}

  @override
  bool onFocusReceived() {
    _focus.requestFocus();
    return true;
  }

  // Keys.

  KeyEventResult _onKey(FocusNode _, KeyEvent event) {
    if (event is KeyUpEvent) return KeyEventResult.ignored;
    if (_menu.currentState!.onKey(event)) return KeyEventResult.handled;
    // Enter and the arrows belong to the signs that are put together.
    if (_code.composing.isValid) return KeyEventResult.skipRemainingHandlers;
    final keys = HardwareKeyboard.instance, command = commandOf(event.logicalKey, keys, isMac: _isMac);
    if (event.logicalKey == LogicalKeyboardKey.contextMenu || event.logicalKey == LogicalKeyboardKey.f10 && keys.isShiftPressed) {
      _menu.currentState!.open(MatrixUtils.transformPoint(_field.getTransformTo(null), _field.caretAt(_code.selection.extent).bottomLeft));
      return KeyEventResult.handled;
    }
    if (command == null) {
      final letter = event.character, isShortcut = keys.isControlPressed != keys.isAltPressed && !_isMac && keys.isControlPressed || keys.isMetaPressed;
      // A letter is for the text and never for the board.
      return letter != null && letter.codeUnitAt(0) >= 0x20 && !isShortcut && !widget.isReadOnly ? KeyEventResult.skipRemainingHandlers : KeyEventResult.ignored;
    }
    return _do(command);
  }

  static const _looking = {'copy', 'all', 'line'};

  KeyEventResult _do(Command command) {
    final (:name, :isExtending) = command;
    if (name == 'escape') {
      _escaped?.cancel();
      _escaped = Timer(_leaving, () {});
      return KeyEventResult.ignored;
    }
    if ((name == 'indent' || name == 'outdent') && (_escaped?.isActive ?? false)) return KeyEventResult.ignored;
    if (widget.isReadOnly && !_looking.contains(name)) return KeyEventResult.ignored;
    switch (name) {
      case 'save' when widget.onSave == null:
        return KeyEventResult.ignored;
      case 'save':
        widget.onSave!();
      case 'blank line' when widget.onRun != null:
        widget.onRun!();
      case 'copy' || 'cut':
        unawaited(_copy(isCut: name == 'cut'));
      case 'paste':
        unawaited(_paste());
      default:
        _code.run(name, isExtending: isExtending, page: _field.page);
    }
    return KeyEventResult.handled;
  }

  /// Without a choice, that is the whole line.
  Future<void> _copy({bool isCut = false}) async {
    final selection = _code.selection, isLine = selection.isCollapsed;
    final text = isLine ? '${_code.lines[selection.extent.index].text}\n' : _code.selectedText;
    _copiedLine = isLine ? text : null;
    if (isCut) isLine ? _code.run('delete lines') : _code.replace(selection.start, selection.end, '');
    await Clipboard.setData(ClipboardData(text: text));
  }

  Future<void> _paste() async {
    final text = (await Clipboard.getData(Clipboard.kTextPlain))?.text;
    if (text == null || text.isEmpty || !mounted) return;
    final selection = _code.selection, cursor = selection.extent;
    if (text != _copiedLine || !selection.isCollapsed) return _code.insert(text);
    final start = CodeLinePosition(index: cursor.index, offset: 0);
    _code.replace(start, start, text, select: CodeLineSelection.collapsed(index: cursor.index + '\n'.allMatches(text).length, offset: cursor.offset));
  }

  // The menu of the right button.

  final _menu = GlobalKey<EditMenuState>();

  List<Act> get _acts {
    final hasNone = _code.selection.isCollapsed;
    return [
      if (!widget.isReadOnly) Act('Cut', isOff: hasNone, onPick: () => _copy(isCut: true)),
      Act('Copy', isOff: hasNone, onPick: _copy),
      if (!widget.isReadOnly) Act('Paste', onPick: _paste),
      Act('Select all', isApart: true, onPick: () => _code.run('all')),
    ];
  }

  /// What is marked stays so if the pointer is on it.
  void _openMenu(Offset point, Offset inWindow) {
    _focus.requestFocus();
    final at = _field.placeAt(point), marked = _code.selection;
    if (marked.isCollapsed || at.compareTo(marked.start) < 0 || at.compareTo(marked.end) > 0) _code.select(CodeLineSelection.at(at));
    _menu.currentState!.open(inWindow);
  }

  // The mouse.

  int _clicks = 0;
  Timer? _clicking, _dragging;
  Offset _last = Offset.zero, _drag = Offset.zero;

  /// What was under the mouse when the button went down. Dragging adds to it.
  CodeLineSelection? _base;

  CodeLineSelection _rangeAt(Offset point) {
    final at = _field.placeAt(point);
    return _clicks == 1 ? CodeLineSelection.at(at) : _clicks == 2 ? _code.wordAt(at) : _code.lineAt(at.index);
  }

  /// Whether the pointer is on a bar at the edge, which has its own hands.
  bool _isOnBar(Offset point) {
    bool scrolls(ScrollController by) => by.hasClients && by.position.maxScrollExtent > 0;
    final size = _field.size;
    return scrolls(_down) && point.dx > size.width - 10 || scrolls(_across) && point.dy > size.height - 10;
  }

  void _onDown(PointerDownEvent event) {
    final point = event.localPosition;
    if (_isOnBar(point)) return;
    // What is around it takes neither the keyboard nor its words meanwhile.
    GestureBinding.instance.gestureArena.add(event.pointer, _Alone()).resolve(GestureDisposition.accepted);
    if (event.buttons == kSecondaryButton) return _openMenu(point, event.position);
    if (_field.isOnNumbers(point) || event.buttons != kPrimaryButton) return;
    _focus.requestFocus();
    if (event.kind == PointerDeviceKind.touch) return _code.select(CodeLineSelection.at(_field.placeAt(point)));
    final isAgain = (_clicking?.isActive ?? false) && (event.position - _last).distance < 4;
    _clicks = isAgain ? _clicks % 3 + 1 : 1;
    _clicking?.cancel();
    _clicking = Timer(const Duration(milliseconds: 500), () {});
    _last = event.position;
    if (HardwareKeyboard.instance.isShiftPressed && _clicks == 1) {
      _base = CodeLineSelection.at(_code.selection.base);
      return _dragTo(point);
    }
    _base = _rangeAt(point);
    _code.select(_base!);
  }

  void _onMove(PointerMoveEvent event) {
    if (_base == null) return;
    _dragTo(event.localPosition);
    final size = _field.size, isOut = !(Offset.zero & size).contains(event.localPosition);
    if (!isOut) {
      _dragging?.cancel();
      _dragging = null;
    } else {
      _dragging ??= Timer.periodic(const Duration(milliseconds: 50), (_) => _dragTo(_drag));
    }
  }

  /// The cursor has to be seen, so this scrolls too.
  void _dragTo(Offset point) {
    _drag = point;
    final base = _base!, now = _rangeAt(point);
    final isBefore = now.start.compareTo(base.start) < 0;
    _code.select(isBefore ? CodeLineSelection(base: base.end, extent: now.start) : CodeLineSelection(base: base.start, extent: now.end.compareTo(base.end) > 0 ? now.end : base.end));
  }

  void _onUp(PointerEvent _) {
    if (_base != null && !_code.selection.isCollapsed) system.keepMarked(_code.selectedText);
    _base = null;
    _dragging?.cancel();
    _dragging = null;
  }

  @override
  Widget build(BuildContext context) {
    final code = Listener(
      onPointerDown: _onDown, onPointerMove: _onMove, onPointerUp: _onUp, onPointerCancel: _onUp,
      child: Scrollable(
        controller: _down, physics: const ClampingScrollPhysics(), excludeFromSemantics: true,
        viewportBuilder: (context, down) => Scrollable(
          controller: _across, axisDirection: AxisDirection.right, physics: const ClampingScrollPhysics(), excludeFromSemantics: true,
          viewportBuilder: (context, across) => CodeField(
            key: _fieldKey, controller: _code, down: down, across: across, ink: _ink!, marked: widget.marked, back: widget.back, hasFocus: _hasFocus,
            label: widget.label ?? '${_code.file}${widget.isReadOnly ? '' : '. Escape and then Tab leaves it'}', isReadOnly: widget.isReadOnly, wraps: widget.wraps, isAsTall: widget.isAsTall,
            onTap: _focus.requestFocus,
          ),
        ),
      ),
    );
    return EditMenu(key: _menu, opener: _focus, acts: () => _acts, child: Focus(
      focusNode: _focus, autofocus: widget.autofocus, onKeyEvent: _onKey, includeSemantics: false, child: MouseRegion(
        cursor: SystemMouseCursors.text, child: UnseenHint(find: (point) => _field.unseenAt(point), moves: _moves, child: code),
      ),
    ));
  }
}
