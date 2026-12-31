// The field that a story is written in, or where one only reads it. It looks as it will be, also
// while somebody writes it.

import 'dart:async';

import 'package:flutter/foundation.dart' show ValueListenable;
import 'package:flutter/gestures.dart';
import 'package:flutter/rendering.dart';
import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';

import '../look/theme.dart';
import '../look/wear.dart' hide Looks;
import '../parts/finding.dart';
import '../parts/hint.dart';
import '../parts/menu.dart';
import '../parts/scrolled.dart';
import '../parts/typing.dart' show drawNow;
import 'draw.dart';
import 'read.dart' show EquationInset, Range;
import 'read.dart' as pieces show Inset;
import 'staying.dart';
import 'story_text.dart';
import 'undoing.dart';
import 'write.dart';

/// Gives nothing if a key does nothing here.
typedef KeyWay = Edit? Function(String text, Range chosen);

/// What brings back the cursor and Ctrl-Z when the story shows again.
typedef StoryMemory = ({TextSelection chosen, double top, AtTop? at, Undoing undoing});

/// `onType` hears all that somebody writes, and `onSave` when they want it in the file.
typedef Writing = ({
  ValueChanged<String> onType, VoidCallback onSave, String hint,

  /// Takes a picture that was copied. Gives whether there was one.
  Future<bool> Function() onPaste,
});

class StoryEditor extends StatefulWidget {
  const StoryEditor({
    super.key, required this.label, required this.text, required this.isValue, required this.names, required this.stand, required this.standsFor, required this.spansOf, required this.onInsets,
    required this.onOpen, this.writing, this.memory, this.isHeld = false,
  });

  /// For screen readers.
  final String label;

  /// If it is another one than what stands here, somebody else wrote it.
  final String text;
  final bool Function(String name) isValue;

  /// All that `isValue` knows. With others, the braces around a name can be a value now.
  final String names;
  /// What stands for an inset. It is asked again when `standsFor` is another one, and not for each letter,
  /// so where the inset is now comes from `insetOf`.
  final Widget Function(BuildContext context, String key, pieces.Inset inset, {required bool isBlock}) stand;
  final Object standsFor;
  final List<InlineSpan>? Function(BuildContext context, EquationInset inset) spansOf;

  /// Which insets there are now, after the frame.
  final ValueChanged<Map<String, pieces.Inset>> onInsets;

  /// Gets the address of a page.
  final ValueChanged<String> onOpen;

  /// Without it, one can only read.
  final Writing? writing;
  final StoryMemory? memory;

  /// Somebody works with its buttons, so the letters around the cursor still show.
  final bool isHeld;

  @override
  State<StoryEditor> createState() => StoryEditorState();
}

const _widest = 660.0;

class StoryEditorState extends State<StoryEditor> implements TextSelectionGestureDetectorBuilderDelegate, Searched {
  late final _text = StoryText(widget.text, isValue: widget.isValue);
  late final _scroll = ScrollController(initialScrollOffset: widget.memory?.top ?? 0);
  late final _undoing = widget.memory?.undoing ?? Undoing();
  final _focus = FocusNode(debugLabel: 'story'), _tip = GlobalKey<RawTooltipState>(), _around = GlobalKey();
  late final _hands = _Hands(this);
  late final _staying = Staying(widget.memory?.at, render: () => _render, text: () => text, above: Gaps.m);
  late var _before = _text.value;
  bool _isOurs = false;

  /// A press on something that hears it by itself, such as a chart. It is for that, and not for the text.
  bool _isOnOwn = false, _comesOnOwn = false;

  /// Where the menu of the right button is.
  Offset? _menu;
  ({String words, Rect at})? _link;
  Timer? _hover;

  /// The link below the pointer, and the one that says or will say what opens it.
  WordsPart? _over, _hinted;

  @override
  final editableTextKey = GlobalKey<EditableTextState>();

  @override
  bool get forcePressEnabled => false;

  @override
  bool get selectionEnabled => true;

  EditableTextState get _editable => editableTextKey.currentState!;
  RenderEditable get _render => _editable.renderEditable;
  Writing? get _writing => widget.writing;
  StoryMemory get memory => (chosen: _text.selection, top: _scroll.hasClients ? _scroll.offset : widget.memory?.top ?? 0, at: _staying.at, undoing: _undoing);
  String get text => _text.text;

  @override
  void initState() {
    super.initState();
    if (widget.memory?.chosen case final chosen? when chosen.isValid) _text.selection = chosen;
    _before = _text.value;
    _hear();
    _text.addListener(_onChange);
    _focus.addListener(_onFocus);
    WidgetsBinding.instance.addPostFrameCallback((_) => _tellInsets());
    _stay();
    _finding = Finding.maybeOf(context)?..changed();
  }

  // Looking for words.

  FindingState? _finding;
  final _places = ValueNotifier<({List<Place> all, int? now})>((all: const [], now: null));

  /// Not in what stands for something else, such as a chart, because nobody sees its text.
  @override
  int findAll(String words) {
    final insets = _text.drawing.insets.values;
    final all = [for (final one in placesOf(text, words)) if (!insets.any((inset) => one.from < inset.to && one.to > inset.from)) one], now = _places.value.now;
    _places.value = (all: all, now: now == null || now >= all.length ? null : now);
    return all.length;
  }

  @override
  void lookAt(int? place) {
    _places.value = (all: _places.value.all, now: place);
    if (place == null) return;
    final from = _places.value.all[place].from;
    WidgetsBinding.instance.addPostFrameCallback((_) {
      if (mounted) _editable.bringIntoView(TextPosition(offset: from));
    });
  }

  @override
  int get next {
    final all = _places.value.all, at = all.indexWhere((one) => one.from >= _text.selection.start);
    return at < 0 ? all.length : at;
  }

  @override
  String? get chosen => _text.selection.isValid ? _text.selection.textInside(text) : null;

  @override
  void goThere() {
    if (_places.value case (:final all, now: final at?)) _text.selection = TextSelection(baseOffset: all[at].from, extentOffset: all[at].to);
    focus();
  }

  void _stay() => WidgetsBinding.instance.addPostFrameCallback((_) {
    if (mounted) _staying.stay(_around.currentContext!.findAncestorStateOfType<ScrollableState>()!.position);
  });

  void _hear() => _text
    ..stand = _stand
    ..spansOf = widget.spansOf
    ..onLink = _onLink;

  @override
  void didUpdateWidget(StoryEditor old) {
    super.didUpdateWidget(old);
    _text.isValue = widget.isValue;
    _hear();
    // The field is built just now, and hears of it only then.
    if (old.isHeld != widget.isHeld || old.names != widget.names || old.text != widget.text) {
      WidgetsBinding.instance.addPostFrameCallback((_) {
        if (!mounted) return;
        _fitActive();
        if (old.names != widget.names) _text.drawAgain();
        set(widget.text);
      });
    }
  }

  @override
  void dispose() {
    _finding?.changed();
    _places.dispose();
    _hover?.cancel();
    _staying.dispose();
    _focus.dispose();
    _text.dispose();
    _scroll.dispose();
    super.dispose();
  }

  /// Somebody else wrote it. Nothing happens if this is what was typed.
  void set(String text) {
    final before = _text.value;
    if (text == before.text) return;
    final change = differenceOf(before.text, text), chosen = before.selection;
    _undoing.forget();
    _put(TextEditingValue(text: text, selection: chosen.copyWith(
      baseOffset: placeAfter(chosen.baseOffset, change).clamp(0, text.length), extentOffset: placeAfter(chosen.extentOffset, change).clamp(0, text.length),
    )));
  }

  void _put(TextEditingValue value) {
    _isOurs = true;
    _text.value = value;
    _isOurs = false;
  }

  /// One click or key that writes something, which one Ctrl-Z takes back.
  bool change(KeyWay how) {
    final edit = how(_text.text, _text.chosen);
    if (edit == null || _writing == null) return false;
    final before = _text.value, chosen = edit.chosen;
    _put(TextEditingValue(text: withEdit(before.text, edit), selection: TextSelection(baseOffset: chosen.from, extentOffset: chosen.to)));
    if (before.text != text) {
      _undoing.did(before, _text.value, isTyped: false);
      _writing!.onType(text);
    }
    _showCursor();
    return true;
  }

  void _undo({required bool isBack}) {
    final value = isBack ? _undoing.undo(text) : _undoing.redo(text);
    if (value == null || _writing == null) return;
    _put(value);
    _writing!.onType(text);
    _showCursor();
  }

  void focus() => _focus.requestFocus();

  /// Something that stands in the text is another one now.
  void drawAgain() => _text.drawAgain();

  /// Opens what stands there.
  void goTo(int place) {
    if (_writing == null) return;
    _text.selection = TextSelection.collapsed(offset: place);
    focus();
  }

  /// Puts the cursor at this place of the window. Gives false if something else is there, or in front.
  bool goUnder(Offset at) {
    final hit = HitTestResult(), own = context.findRenderObject();
    WidgetsBinding.instance.hitTestInView(hit, at, View.of(context).viewId);
    if (_writing == null || !hit.path.any((one) => one.target == own)) return false;
    goTo(_editable.renderEditable.getPositionForPoint(at).offset);
    return true;
  }

  /// After something else stood in its place.
  void comeBack() {
    focus();
    _showCursor();
  }

  void _showCursor() => WidgetsBinding.instance.addPostFrameCallback((_) {
    if (mounted) _editable.bringIntoView(_text.selection.extent);
  });

  void _fitActive() => _text.isActive = _writing != null && (_focus.hasFocus || widget.isHeld || _menu != null);

  void _onFocus() {
    _fitActive();
    if (!_focus.hasFocus) _writing?.onSave();
  }

  /// Not drawn yet.
  bool _isNew = false;

  void _onChange() {
    final before = _before, now = _before = _text.value;
    if (before.text != now.text) {
      if (!_isNew) WidgetsBinding.instance.addPostFrameCallback((_) => _isNew = false);
      _isNew = true;
      _finding?.changed();
      _forgetLink();
      if (!_isOurs) {
        _undoing.did(before, now, isTyped: true);
        _writing?.onType(now.text);
      }
    }
    // Insets come and go with the letters and with the cursor.
    _tellInsets();
    if ((before.text.isEmpty) != now.text.isEmpty) setState(() {});
  }

  /// As it is now. Its place in the text changes with the letters before it.
  pieces.Inset? insetOf(String key) => _text.drawing.insets[key];

  Map<String, pieces.Inset> _told = const {};

  void _tellInsets() {
    final now = _text.drawing.insets;
    if (identical(now, _told)) return;
    _told = now;
    widget.onInsets(now);
  }

  void _onLink(WordsPart? link) {
    final before = _over;
    _over = link;
    if (link == null) {
      // Each time the text is drawn again, the pointer leaves the link and comes back to it.
      scheduleMicrotask(() => _over == null ? _forgetLink() : null);
      return;
    }
    if (link.from == (before ?? _hinted)?.from) return;
    _forgetLink();
    _hinted = link;
    _hover = Timer(const Duration(milliseconds: 500), () {
      final boxes = _render.getBoxesForSelection(TextSelection(baseOffset: link.from, extentOffset: link.to));
      if (!mounted || boxes.isEmpty) return;
      setState(() => _link = (words: link.about!, at: boxes.first.toRect()));
      WidgetsBinding.instance.addPostFrameCallback((_) => _tip.currentState?.ensureTooltipVisible());
    });
  }

  void _forgetLink() {
    _hover?.cancel();
    _hinted = null;
    if (_link == null || !mounted) return;
    RawTooltip.dismissAllToolTips();
    setState(() => _link = null);
  }

  /// The address below the pointer, if it is on a link.
  String? _addressAt(Offset at) {
    final place = _render.getPositionForPoint(at).offset;
    for (final mark in _text.drawing.marks) {
      if (mark is! Looks || mark.address == null || place < mark.from || place > mark.to) continue;
      final own = _render.globalToLocal(at);
      if (_render.getBoxesForSelection(TextSelection(baseOffset: mark.from, extentOffset: mark.to)).any((box) => box.toRect().inflate(2).contains(own))) return mark.address;
    }
    return null;
  }

  /// A block hears a press by itself. Only an equation, or a card with a mistake, is one on the text.
  Widget _stand(BuildContext context, String key, pieces.Inset inset, {required bool isBlock}) {
    final child = widget.stand(context, key, inset, isBlock: isBlock);
    if (!isBlock) return child;
    return MouseRegion(cursor: MouseCursor.defer, child: Listener(onPointerDown: (_) => _comesOnOwn = true, child: child));
  }

  void _openMenu(Offset at) {
    setState(() => _menu = at);
    _fitActive();
  }

  void _closeMenu() {
    if (!mounted) return;
    setState(() => _menu = null);
    _fitActive();
  }

  List<Act> get _acts {
    final isMarked = !_text.selection.isCollapsed, isOff = _writing == null;
    return [
      if (!isOff) Act('Cut', isOff: !isMarked, onPick: () => _editable.cutSelection(SelectionChangedCause.toolbar)),
      Act('Copy', isOff: !isMarked, onPick: () => _editable.copySelection(SelectionChangedCause.toolbar)),
      if (!isOff) Act('Paste', onPick: () => _paste(SelectionChangedCause.toolbar)),
      Act('Select all', isOff: text.isEmpty, isApart: true, onPick: () => _editable.selectAll(SelectionChangedCause.toolbar)),
    ];
  }

  /// Some programs give a picture of the text along with it, and then the text counts.
  Future<void> _paste(SelectionChangedCause cause) async {
    if (await Clipboard.hasStrings() || !await _writing!.onPaste()) await _editable.pasteText(cause);
  }

  late final Map<ShortcutActivator, KeyWay> _keys = {
    for (final isMac in [false, true]) ...{
      SingleActivator(LogicalKeyboardKey.keyB, control: !isMac, meta: isMac): bold,
      SingleActivator(LogicalKeyboardKey.keyI, control: !isMac, meta: isMac): italic,
      SingleActivator(LogicalKeyboardKey.keyK, control: !isMac, meta: isMac): link,
    },
    const SingleActivator(LogicalKeyboardKey.enter): goOn,
    const SingleActivator(LogicalKeyboardKey.tab): (text, chosen) => shift(text, chosen, 1),
    const SingleActivator(LogicalKeyboardKey.tab, shift: true): (text, chosen) => shift(text, chosen, -1),
  };

  /// They ask where the lines are.
  static final _ofLines = {
    LogicalKeyboardKey.arrowUp, LogicalKeyboardKey.arrowDown, LogicalKeyboardKey.home, LogicalKeyboardKey.end, LogicalKeyboardKey.pageUp, LogicalKeyboardKey.pageDown,
  };

  KeyEventResult _onKey(FocusNode _, KeyEvent event) {
    if (event is KeyUpEvent || _writing == null || !_focus.hasFocus) return KeyEventResult.ignored;
    final keys = HardwareKeyboard.instance, key = event.logicalKey, isMod = keys.isControlPressed || keys.isMetaPressed, composing = _text.value.composing;
    // Enter and the arrows belong to the signs that are put together.
    if (composing.isValid && !composing.isCollapsed) return KeyEventResult.ignored;
    if (isMod && key == LogicalKeyboardKey.keyS) {
      _writing!.onSave();
      return KeyEventResult.handled;
    }
    if (key == LogicalKeyboardKey.contextMenu || (key == LogicalKeyboardKey.f10 && keys.isShiftPressed)) {
      _openMenu(_render.localToGlobal(_render.getLocalRectForCaret(_text.selection.extent).bottomLeft));
      return KeyEventResult.handled;
    }
    for (final MapEntry(key: activator, value: how) in _keys.entries) {
      if (activator.accepts(event, keys)) return change(how) ? KeyEventResult.handled : KeyEventResult.ignored;
    }
    if (_isNew && (_ofLines.contains(key) || isMod)) {
      drawNow(_editable);
      _isNew = false;
    }
    final isArrow = key == LogicalKeyboardKey.arrowDown || key == LogicalKeyboardKey.arrowUp;
    if (!isArrow || isMod || keys.isShiftPressed || keys.isAltPressed || !_text.selection.isCollapsed) return KeyEventResult.ignored;
    return _goInto(isDown: key == LogicalKeyboardKey.arrowDown) ? KeyEventResult.handled : KeyEventResult.ignored;
  }

  /// A block is no line: the arrows open the text of an equation, and go over a chart, which has a form.
  bool _goInto({required bool isDown}) {
    final at = _text.selection.extentOffset, run = _render.startVerticalCaretMovement(_text.selection.extent);
    if (!(isDown ? run.moveNext() : run.movePrevious())) return false;
    final next = run.current.offset, puts = _text.drawing.marks.whereType<Put>().where((put) => put.isBlock && put.from < put.to);
    final (first, last) = isDown ? (at, next) : (next, at);
    final met = puts.where((put) => put.to >= first && put.from <= last && !(put.from <= at && at <= put.to));
    if (met.isEmpty) return false;
    final put = isDown ? met.first : met.last;
    // At the end of the story there is nothing behind it.
    final beyond = isDown ? put.to + 1 : put.from - 1, isThere = beyond >= 0 && beyond <= text.length;
    _text.selection = TextSelection.collapsed(offset: !put.isPassed || !isThere ? (isDown ? put.from : put.to) : beyond);
    _showCursor();
    return true;
  }

  @override
  Widget build(BuildContext context) {
    final look = Look.of(context), colours = look.colours, isRead = _writing == null, style = look.words().copyWith(height: storyLine);
    final field = Actions(
      actions: {
        UndoTextIntent: CallbackAction<UndoTextIntent>(onInvoke: (_) => _undo(isBack: true)),
        RedoTextIntent: CallbackAction<RedoTextIntent>(onInvoke: (_) => _undo(isBack: false)),
        if (!isRead) PasteTextIntent: CallbackAction<PasteTextIntent>(onInvoke: (intent) => _paste(intent.cause)),
      },
      child: EditableText(
        key: editableTextKey, controller: _text, focusNode: _focus, style: style, strutStyle: StrutStyle.disabled, readOnly: isRead, showCursor: !isRead,
        cursorColor: colours.text, cursorWidth: Shapes.line, backgroundCursorColor: colours.soft, selectionColor: colours.main.withValues(alpha: 0.4),
        maxLines: null, rendererIgnoresPointer: true, mouseCursor: SystemMouseCursors.text, autocorrect: false, enableSuggestions: false, keyboardType: TextInputType.multiline,
      ),
    );
    return LayoutBuilder(builder: (context, room) {
      final all = StandsFor(what: widget.standsFor, child: ConstrainedBox(
        constraints: BoxConstraints(minHeight: room.maxHeight.isFinite ? room.maxHeight : 0, minWidth: room.maxWidth),
        child: Focus(
          canRequestFocus: false, skipTraversal: true, onKeyEvent: _onKey,
          child: MouseRegion(cursor: SystemMouseCursors.text, child: MergeSemantics(child: Semantics(
            label: widget.label, hint: text.isEmpty ? _writing?.hint : null,
            child: _hands.buildGestureDetector(behavior: HitTestBehavior.opaque, child: Listener(
              behavior: HitTestBehavior.opaque,
              onPointerDown: (_) {
                _isOnOwn = _comesOnOwn;
                _comesOnOwn = false;
              },
              child: Align(alignment: Alignment.topLeft, child: ConstrainedBox(
                constraints: const BoxConstraints(maxWidth: _widest),
                child: Padding(
                  padding: const EdgeInsets.fromLTRB(Gaps.l, Gaps.m, Gaps.l - forCursor, Gaps.xxl),
                  child: Stack(key: _around, clipBehavior: Clip.none, children: [
                    if (text.isEmpty && _writing != null) ExcludeSemantics(child: Text(_writing!.hint, style: style.copyWith(color: colours.soft))),
                    CustomPaint(painter: _Behind(_text, _places, () => _render, look), child: field),
                    if (_link case (:final words, :final at)) Positioned.fromRect(rect: at, child: IgnorePointer(child: Hint(tip: _tip, words: words, child: const SizedBox.expand()))),
                    if (_menu case final at?) Positioned.fromRect(
                      rect: (_around.currentContext!.findRenderObject()! as RenderBox).globalToLocal(at) & const Size(1, 1),
                      child: Menu(words: 'The text', opener: _focus, items: _acts, onClose: _closeMenu),
                    ),
                  ]),
                ),
              )),
            )),
          ))),
        ),
      ));
      // The keyboard scrolls what one can only read, and else it goes on with the cursor.
      final sized = NotificationListener<SizeChangedLayoutNotification>(
        onNotification: (_) {
          _stay();
          return true;
        },
        child: SizeChangedLayoutNotifier(child: all),
      );
      return isRead ? Scrolled.one(sized, padding: EdgeInsets.zero) : Barred(_scroll, child: SingleChildScrollView(controller: _scroll, child: sized));
    });
  }
}

/// The grounds of code, below the letters.
class _Behind extends CustomPainter {
  _Behind(this.text, this.places, this.render, this.look) : super(repaint: Listenable.merge([text, places]));
  final StoryText text;
  final ValueListenable<({List<Place> all, int? now})> places;
  final RenderEditable Function() render;
  final Look look;

  @override
  void paint(Canvas canvas, Size size) {
    final own = render(), tag = Paint()..color = look.colours.tag, well = Paint()..color = look.colours.well;
    const half = storyLine * Fonts.point / 2;
    // As high as the letters, and not as the whole line.
    final letters = TextPainter(text: TextSpan(text: 'x', style: look.words(size: Fonts.point, isCode: true)), textDirection: TextDirection.ltr)..layout();
    final high = letters.height;
    letters.dispose();
    double middleOf(int place) => own.getLocalRectForCaret(TextPosition(offset: place)).center.dy;
    for (final mark in text.drawing.marks) {
      if (mark is LineLook && mark.look == 'code-block') {
        canvas.drawRect(Rect.fromLTRB(-Gaps.l, middleOf(mark.from) - half, size.width + Gaps.l - forCursor, middleOf(mark.to) + half), well);
      } else if (mark is Looks && mark.look == 'code') {
        // One ground for each line, also where its letters come in pieces.
        final grounds = <Rect>[];
        for (final box in own.getBoxesForSelection(TextSelection(baseOffset: mark.from, extentOffset: mark.to))) {
          final middle = (box.top + box.bottom) / 2, piece = Rect.fromLTRB(box.left, middle - high / 2, box.right, middle + high / 2);
          if (piece.isEmpty) continue;
          final isOnSame = grounds.isNotEmpty && (grounds.last.center.dy - middle).abs() < half;
          isOnSame ? grounds.last = grounds.last.expandToInclude(piece) : grounds.add(piece);
        }
        for (final ground in grounds) {
          canvas.drawRRect(RRect.fromRectAndRadius(ground, const Radius.circular(Shapes.roundWell)), tag);
        }
      }
    }
    final (:all, :now) = places.value;
    for (final (i, place) in all.indexed) {
      if (place.to > text.text.length) break;
      for (final box in own.getBoxesForSelection(TextSelection(baseOffset: place.from, extentOffset: place.to))) {
        if (box.right > box.left) paintPlace(canvas, box.toRect(), look.colours, isNow: i == now);
      }
    }
  }

  @override
  bool shouldRepaint(_Behind old) => old.look != look || old.text != text;
}

/// The pointer in the text, as everywhere on the system, but with our own menu. A press on a chart
/// is not for the text.
class _Hands extends TextSelectionGestureDetectorBuilder {
  _Hands(this.field) : super(delegate: field);
  final StoryEditorState field;
  Offset _at = Offset.zero;

  /// With Ctrl and a click, a page opens. The cursor would show the letters of its address.
  bool _isOpening = false;

  bool get _isOwn => field._isOnOwn || _isOpening;

  @override
  void onTapDown(TapDragDownDetails details) {
    final keys = HardwareKeyboard.instance, isMod = keys.isControlPressed || keys.isMetaPressed;
    final address = isMod && !field._isOnOwn ? field._addressAt(details.globalPosition) : null;
    _isOpening = address != null;
    if (address != null) field.widget.onOpen(address);
    if (!_isOwn) super.onTapDown(details);
  }

  @override
  void onSingleTapUp(TapDragUpDetails details) => _isOwn ? null : super.onSingleTapUp(details);
  @override
  void onDoubleTapDown(TapDragDownDetails details) => _isOwn ? null : super.onDoubleTapDown(details);
  @override
  void onTripleTapDown(TapDragDownDetails details) => _isOwn ? null : super.onTripleTapDown(details);
  @override
  void onDragSelectionStart(TapDragStartDetails details) => _isOwn ? null : super.onDragSelectionStart(details);
  @override
  void onDragSelectionUpdate(TapDragUpdateDetails details) => _isOwn ? null : super.onDragSelectionUpdate(details);
  @override
  void onDragSelectionEnd(TapDragEndDetails details) => _isOwn ? null : super.onDragSelectionEnd(details);
  @override
  void onSingleLongTapStart(LongPressStartDetails details) => _isOwn ? null : super.onSingleLongTapStart(details);
  @override
  void onSingleLongTapMoveUpdate(LongPressMoveUpdateDetails details) => _isOwn ? null : super.onSingleLongTapMoveUpdate(details);
  @override
  void onSingleLongTapEnd(LongPressEndDetails details) => _isOwn ? null : super.onSingleLongTapEnd(details);

  @override
  void onSecondaryTapDown(TapDownDetails details) {
    super.onSecondaryTapDown(details);
    _at = details.globalPosition;
  }

  @override
  void onSecondaryTap() {
    if (field._isOnOwn) return;
    final marked = field._text.selection, at = renderEditable.getPositionForPoint(_at).offset;
    final isOnMarked = marked.isValid && !marked.isCollapsed && marked.start <= at && at <= marked.end;
    if (!isOnMarked) renderEditable.selectPositionAt(from: _at, cause: SelectionChangedCause.tap);
    field._openMenu(_at);
  }
}
