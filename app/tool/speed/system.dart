// The system that types into the app. It stands where the engine would, and says the same: it keeps the text of the
// field, changes it for each key, and tells the app over the channel for text. The real one hears of nothing.

import 'dart:ui' as ui;

import 'package:cakrawala_app/core/door.dart' show Json;
import 'package:flutter/services.dart';

const _codec = JSONMethodCodec(), _channel = 'flutter/textinput';
const _nothing = TextEditingValue(selection: TextSelection.collapsed(offset: 0));

class System extends BinaryMessenger {
  System(this._real);
  final BinaryMessenger _real;

  int? _client;
  bool _wantsSteps = false;
  TextEditingValue value = _nothing;

  /// How long it takes until the system hears what the app says. In between, both can say something.
  Duration late = Duration.zero;

  bool get hasField => _client != null;

  @override
  Future<ByteData?>? send(String channel, ByteData? message) {
    if (channel != _channel) return _real.send(channel, message);
    final MethodCall(:method, :arguments) = _codec.decodeMethodCall(message);
    // The answer says that it has heard.
    return Future.delayed(late, () {
      _hear(method, arguments);
      return _codec.encodeSuccessEnvelope(null);
    });
  }

  void _hear(String method, dynamic about) {
    switch (method) {
      case 'TextInput.setClient':
        final [id as int, config as Json] = about as List;
        _client = id;
        _wantsSteps = config['enableDeltaModel'] ?? false;
        value = _nothing;
      case 'TextInput.clearClient':
        _client = null;
      case 'TextInput.setEditingState':
        final said = TextEditingValue.fromJSON(about as Json);
        // The engine puts a cursor that is nowhere to the start.
        value = said.selection.isValid ? said : said.copyWith(selection: _nothing.selection);
    }
  }

  @override
  void setMessageHandler(String channel, MessageHandler? handler) => _real.setMessageHandler(channel, handler);

  @override
  // ignore: deprecated_member_use
  Future<void> handlePlatformMessage(String channel, ByteData? data, ui.PlatformMessageResponseCallback? callback) => _real.handlePlatformMessage(channel, data, callback);

  /// One key that gives a letter.
  void type(String letter) => _change(value.selection.start, value.selection.end, letter, TextRange.empty);

  /// What is put together so far, in place of what it was before.
  void compose(String text) {
    final (:start, :end) = _open;
    _change(start, end, text, TextRange(start: start, end: start + text.length));
  }

  /// What came out of it. `keeps` still counts it as open, and `done` has to follow.
  void commit(String text, {bool keeps = false}) => keeps ? compose(text) : _change(_open.start, _open.end, text, TextRange.empty);

  /// Nothing is open any more.
  void done() => _tell(value.copyWith(composing: TextRange.empty), '', -1, -1);

  ({int start, int end}) get _open => value.composing.isValid ? (start: value.composing.start, end: value.composing.end) : (start: value.selection.start, end: value.selection.end);

  void _change(int start, int end, String text, TextRange composing) => _tell(
    TextEditingValue(text: value.text.replaceRange(start, end, text), selection: TextSelection.collapsed(offset: start + text.length), composing: composing), text, start, end,
  );

  void _tell(TextEditingValue next, String text, int start, int end) {
    final old = value;
    value = next;
    final state = {
      'selectionBase': next.selection.baseOffset, 'selectionExtent': next.selection.extentOffset, 'selectionAffinity': 'TextAffinity.downstream',
      'selectionIsDirectional': false, 'composingBase': next.composing.start, 'composingExtent': next.composing.end,
    };
    final call = _wantsSteps
        ? MethodCall('TextInputClient.updateEditingStateWithDeltas', [_client, {'deltas': [{'oldText': old.text, 'deltaText': text, 'deltaStart': start, 'deltaEnd': end, ...state}]}])
        : MethodCall('TextInputClient.updateEditingState', [_client, {'text': next.text, ...state}]);
    // Exactly where the engine puts it.
    ui.channelBuffers.push(_channel, _codec.encodeMethodCall(call), (_) {});
  }
}
