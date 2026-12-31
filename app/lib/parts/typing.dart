// What is typed into, without an edge or a name. Every field of the app is made of it, so the
// cursor, the marks, the keys, undo and the menu of the right button are the same everywhere.

import 'dart:ui' show BoxHeightStyle;

import 'package:flutter/gestures.dart';
import 'package:flutter/semantics.dart';
import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';

import '../look/theme.dart';
import '../look/wear.dart';
import 'edit_menu.dart';
import 'marking.dart';
import 'menu.dart';

class Typing extends StatefulWidget {
  const Typing({
    super.key, required this.words, required this.value, required this.onType, required this.style, this.hint, this.hintColour, this.why, this.isWrong = false,
    this.isOff = false,
    this.isFirst = false, this.isPicked = false, this.align = TextAlign.start, this.rows, this.most, this.only, this.make, this.onKey, this.onLeave, this.focus,
  });

  /// What belongs into it, for screen readers.
  final String words;

  /// What stands in it. If `onType` does not lead to another one, the text goes back to it.
  final String value;
  final ValueChanged<String> onType;
  final TextStyle style;

  /// In the empty field.
  final String? hint;
  final Color? hintColour;

  /// Why what is in it cannot be used, for screen readers.
  final String? why;
  final bool isWrong, isOff;

  /// It gets the keyboard as soon as it is there.
  final bool isFirst;

  /// Whoever comes here can type over what is there. With Tab, that is always so.
  final bool isPicked;
  final TextAlign align;

  /// Several lines, and so many of them at least. Without it, there is only one line.
  final int? rows;
  final int? most;

  /// The only letters that arrive.
  final RegExp? only;

  /// Makes something else of the text while it is typed. `onType` could do that too, but only for the
  /// next frame, and a letter that comes before it would be lost.
  final String Function(String text)? make;

  /// Hears each key before the field does. Not while signs are put together, as in Chinese.
  final KeyEventResult Function(KeyEvent event)? onKey;

  /// Somebody goes somewhere else.
  final VoidCallback? onLeave;
  final FocusNode? focus;

  @override
  State<Typing> createState() => TypingState();
}

/// Builds and lays out what waits for the next frame. A key can come before the letters ahead of it are
/// drawn, and Flutter asks what is drawn where a line ends, and even for the text when it goes up or down.
void drawNow(EditableTextState editable) {
  final all = WidgetsBinding.instance;
  all.buildOwner!.buildScope(all.rootElement!);
  editable.renderEditable.owner!.flushLayout();
}

class TypingState extends State<Typing> implements TextSelectionGestureDetectorBuilderDelegate {
  late final _text = TextEditingController(text: widget.value);
  final _scroll = ScrollController();
  FocusNode? _own;
  FocusNode get _focus => widget.focus ?? (_own ??= FocusNode());
  late final _hands = _Hands(this);
  bool _hasFocus = false;

  final _menu = GlobalKey<EditMenuState>();

  @override
  final editableTextKey = GlobalKey<EditableTextState>();

  @override
  bool get forcePressEnabled => false;

  @override
  bool get selectionEnabled => true;

  EditableTextState get _editable => editableTextKey.currentState!;

  @override
  void initState() {
    super.initState();
    _focus.addListener(_onFocus);
    if (widget.isFirst && !widget.isOff) _focus.requestFocus();
  }

  @override
  void didUpdateWidget(Typing old) {
    super.didUpdateWidget(old);
    if (old.focus != widget.focus) {
      (old.focus ?? _own)?.removeListener(_onFocus);
      _focus.addListener(_onFocus);
    }
    if (old.value != widget.value || _text.text != widget.value) _fit();
  }

  @override
  void dispose() {
    _focus.removeListener(_onFocus);
    _own?.dispose();
    _text.dispose();
    _scroll.dispose();
    super.dispose();
  }

  bool get _isComposing => _text.value.isComposingRangeValid && !_text.value.composing.isCollapsed;

  void _fit() {
    // Signs that are put together would fall apart. When they are ready, `onType` hears of them.
    if (_text.text == widget.value || _isComposing) return;
    final at = _text.selection.extentOffset, end = widget.value.length;
    _text.value = TextEditingValue(text: widget.value, selection: TextSelection.collapsed(offset: at < 0 || at > end ? end : at));
  }

  void _onFocus() {
    if (_focus.hasFocus == _hasFocus) return;
    if (mounted) setState(() => _hasFocus = _focus.hasFocus);
    if (_focus.hasFocus) return;
    widget.onLeave?.call();
  }

  void _onType(String text) {
    _menu.currentState?.close();
    widget.onType(text);
    // Nobody took it, or somebody made something else of it.
    WidgetsBinding.instance.addPostFrameCallback((_) {
      if (mounted) _fit();
    });
  }

  /// Marks everything in it, so that what is typed next takes its place.
  void pickAll() => _text.selection = TextSelection(baseOffset: 0, extentOffset: _text.text.length);

  List<Act> get _acts {
    final isMarked = !_text.selection.isCollapsed;
    return [
      Act('Cut', isOff: !isMarked, onPick: () => _editable.cutSelection(SelectionChangedCause.toolbar)),
      Act('Copy', isOff: !isMarked, onPick: () => _editable.copySelection(SelectionChangedCause.toolbar)),
      Act('Paste', onPick: () => _editable.pasteText(SelectionChangedCause.toolbar)),
      Act('Select all', isOff: _text.text.isEmpty, isApart: true, onPick: () => _editable.selectAll(SelectionChangedCause.toolbar)),
    ];
  }

  KeyEventResult _onKey(FocusNode _, KeyEvent event) {
    if (event is KeyUpEvent) return KeyEventResult.ignored;
    if (_menu.currentState!.onKey(event)) return KeyEventResult.handled;
    // Enter and the arrows belong to the signs that are put together.
    if (_isComposing) return KeyEventResult.ignored;
    if (_editable.renderEditable.plainText != _text.text) drawNow(_editable);
    if (event is KeyDownEvent && (event.logicalKey == LogicalKeyboardKey.contextMenu ||
        (event.logicalKey == LogicalKeyboardKey.f10 && HardwareKeyboard.instance.isShiftPressed))) {
      _menu.currentState!.open(_focus.rect.bottomLeft);
      return KeyEventResult.handled;
    }
    return widget.onKey?.call(event) ?? KeyEventResult.ignored;
  }

  @override
  Widget build(BuildContext context) {
    final Typing(:words, :value, :style, :hint, :why, :isWrong, :isOff, :align, :rows, :most, :only, :make) = widget;
    final colours = Look.of(context).colours, hinted = style.copyWith(color: isOff ? colours.onOff : widget.hintColour ?? colours.hint),
      isEmpty = _text.text.isEmpty;
    final validation = isWrong ? SemanticsValidationResult.invalid : SemanticsValidationResult.none;
    if (isOff) {
      return Semantics(
        container: true, textField: true, enabled: false, label: words, value: value, validationResult: validation, hint: why,
        child: ExcludeSemantics(child: SizedBox(width: double.infinity, child: Text(
          value.isEmpty ? hint ?? '' : value, style: value.isEmpty ? hinted : style.copyWith(color: colours.onOff), textAlign: align, maxLines: rows ?? 1,
          softWrap: rows != null,
        ))),
      );
    }
    final typed = EditableText(
      key: editableTextKey, controller: _text, focusNode: _focus, style: style, textAlign: align,
      cursorColor: style.color ?? colours.text, cursorWidth: Shapes.line, backgroundCursorColor: colours.soft,
      selectionColor: _hasFocus ? colours.main.withValues(alpha: 0.4) : null,
      selectionHeightStyle: BoxHeightStyle.max, maxLines: rows == null ? 1 : null, minLines: rows, scrollController: _scroll, rendererIgnoresPointer: true,
      mouseCursor: SystemMouseCursors.text,
      inputFormatters: [
        if (only != null) FilteringTextInputFormatter.allow(only), if (make != null) _Makes(make), if (most != null) LengthLimitingTextInputFormatter(most),
      ],
      autocorrect: false, enableSuggestions: false, onChanged: _onType,
      // Enter does not take the keyboard away.
      onEditingComplete: () {},
    );
    return OwnHands(child: EditMenu(
      key: _menu, opener: _focus, acts: () => _acts,
      child: Focus(
        canRequestFocus: false, skipTraversal: true, onKeyEvent: _onKey,
        child: MergeSemantics(child: Semantics(
          label: words, hint: why ?? (isEmpty ? hint : null), validationResult: validation,
          child: _hands.buildGestureDetector(behavior: HitTestBehavior.opaque, child: ListenableBuilder(listenable: _text, builder: (context, _) => Stack(
            alignment: align == TextAlign.center ? Alignment.topCenter : Alignment.topLeft,
            children: [
              if (_text.text.isEmpty && hint != null)
                ExcludeSemantics(child: Text(hint, style: hinted, textAlign: align, maxLines: rows ?? 1, softWrap: rows != null, overflow: TextOverflow.clip)),
              typed,
            ],
          ))),
        )),
      ),
    ));
  }
}

class _Makes extends TextInputFormatter {
  _Makes(this.make);
  final String Function(String text) make;

  @override
  TextEditingValue formatEditUpdate(TextEditingValue old, TextEditingValue now) {
    if (now.isComposingRangeValid && !now.composing.isCollapsed) return now;
    final text = make(now.text);
    if (text == now.text) return now;
    // The cursor stays behind the letters that it was behind.
    int placeOf(int at) => at < 0 ? text.length : make(now.text.substring(0, at)).length.clamp(0, text.length);
    return TextEditingValue(text: text, selection: TextSelection(
      baseOffset: placeOf(now.selection.baseOffset), extentOffset: placeOf(now.selection.extentOffset),
    ));
  }
}

/// The pointer in a field, as everywhere on the system, but with our own menu.
class _Hands extends TextSelectionGestureDetectorBuilder {
  _Hands(this.field) : super(delegate: field);
  final TypingState field;
  bool _comes = false;
  Offset _at = Offset.zero;

  @override
  void onTapDown(TapDragDownDetails details) {
    _comes = !field._focus.hasFocus;
    super.onTapDown(details);
  }

  @override
  void onSingleTapUp(TapDragUpDetails details) {
    super.onSingleTapUp(details);
    if (_comes && field.widget.isPicked) field.pickAll();
  }

  @override
  void onSecondaryTapDown(TapDownDetails details) {
    super.onSecondaryTapDown(details);
    _at = details.globalPosition;
  }

  @override
  void onSecondaryTap() {
    final marked = field._text.selection, at = renderEditable.getPositionForPoint(_at).offset;
    final isOnMarked = marked.isValid && !marked.isCollapsed && marked.start <= at && at <= marked.end;
    if (!renderEditable.hasFocus || !isOnMarked) renderEditable.selectPositionAt(from: _at, cause: SelectionChangedCause.tap);
    field._menu.currentState!.open(_at);
  }
}
