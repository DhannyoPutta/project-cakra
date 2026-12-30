import 'dart:async';

import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';

/// Takes letters from the system, with those that an input program puts together step by step.
class CustomTextEdit extends StatefulWidget {
  const CustomTextEdit({super.key, required this.child, required this.onInsert, required this.onComposing, required this.onEnter, required this.onKeyEvent, required this.focusNode, required this.autofocus});

  final Widget child;
  final void Function(String text) onInsert;
  final void Function(String? text) onComposing;
  final void Function() onEnter;
  final KeyEventResult Function(FocusNode node, KeyEvent event) onKeyEvent;
  final FocusNode focusNode;
  final bool autofocus;

  @override
  CustomTextEditState createState() => CustomTextEditState();
}

class CustomTextEditState extends State<CustomTextEdit> with TextInputClient {
  TextInputConnection? _connection;
  TextEditingValue _value = TextEditingValue.empty;
  String _known = '';
  Timer? _rest;

  @override
  void initState() {
    super.initState();
    widget.focusNode.addListener(_onFocusChange);
  }

  @override
  void didUpdateWidget(CustomTextEdit old) {
    super.didUpdateWidget(old);
    if (widget.focusNode == old.focusNode) return;
    old.focusNode.removeListener(_onFocusChange);
    widget.focusNode.addListener(_onFocusChange);
    _onFocusChange();
  }

  @override
  void dispose() {
    widget.focusNode.removeListener(_onFocusChange);
    _close();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) => Focus(focusNode: widget.focusNode, autofocus: widget.autofocus, onKeyEvent: _onKeyEvent, child: widget.child);

  void _onFocusChange() {
    if (!widget.focusNode.hasFocus) {
      _close();
    } else if (_connection?.attached != true) {
      _value = TextEditingValue.empty;
      _known = '';
      _connection = TextInput.attach(this, TextInputConfiguration(viewId: View.of(context).viewId, inputAction: TextInputAction.newline, autocorrect: false, enableSuggestions: false, enableIMEPersonalizedLearning: false))
        ..show()
        ..setEditingState(_value);
    }
  }

  void _close() {
    _rest?.cancel();
    if (_connection?.attached == true) _connection!.close();
    _connection = null;
    if (!_value.composing.isCollapsed && mounted) widget.onComposing(null);
    _value = TextEditingValue.empty;
  }

  /// Where the window of an input program belongs.
  void setEditableRect(Size size, Matrix4 transform, Rect caret) {
    if (_connection?.attached != true) return;
    _connection!
      ..setEditableSizeAndTransform(size, transform)
      ..setComposingRect(caret)
      ..setCaretRect(caret);
  }

  KeyEventResult _onKeyEvent(FocusNode node, KeyEvent event) => _value.composing.isCollapsed ? widget.onKeyEvent(node, event) : KeyEventResult.skipRemainingHandlers;

  @override
  TextEditingValue get currentTextEditingValue => _value;

  @override
  AutofillScope? get currentAutofillScope => null;

  @override
  void updateEditingValue(TextEditingValue value) {
    _value = value;
    if (!value.composing.isCollapsed) return widget.onComposing(value.composing.textInside(value.text));
    widget.onComposing(null);

    // The system is told late, so the next letter can still come behind this one. Only what is new counts.
    final text = value.text, known = text.startsWith(_known) ? _known : '';
    if (text.length > known.length) widget.onInsert(text.substring(known.length));
    _known = text;

    // Once nobody types.
    _rest?.cancel();
    _rest = Timer(const Duration(milliseconds: 500), () {
      if (_connection?.attached != true || _known.isEmpty) return;
      _known = '';
      _value = TextEditingValue.empty;
      _connection!.setEditingState(_value);
    });
  }

  @override
  void performAction(TextInputAction action) => widget.onEnter();

  @override
  void connectionClosed() => _connection = null;

  @override
  void updateFloatingCursor(RawFloatingCursorPoint point) {}

  @override
  void showAutocorrectionPromptRect(int start, int end) {}

  @override
  void performPrivateCommand(String action, Map<String, dynamic> data) {}
}
