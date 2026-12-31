// How large everything in the window is, as Ctrl with plus, minus and zero do it in a browser.
//
// Flutter is told that the screen has more or fewer points for a millimetre than it has. So all of it is
// drawn as sharp as before, and nothing in the app has to know. Only what comes from the system or goes to
// it is still in the points of the screen: the pointer, files that are dropped (`system.dart`), and where
// a letter is being written.

import 'dart:ui' as ui;

import 'package:flutter/foundation.dart';
import 'package:flutter/gestures.dart';
import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';

const steps = [0.8, 0.9, 1.0, 1.1, 1.25, 1.5, 1.75, 2.0];

/// The one of the window. The core keeps it with the look (`main.dart`).
final larger = Larger();

class Larger extends ValueNotifier<double> {
  Larger() : super(1);

  /// Only for what nobody else wanted. In the terminal, the program there comes first.
  KeyEventResult onKey(KeyEvent event) {
    final keys = HardwareKeyboard.instance, isMac = defaultTargetPlatform == TargetPlatform.macOS;
    final hasOwn = isMac ? keys.isMetaPressed && !keys.isControlPressed : keys.isControlPressed && !keys.isMetaPressed;
    if (event is KeyUpEvent || !hasOwn || keys.isAltPressed) return KeyEventResult.ignored;
    switch (event.logicalKey) {
      // Plus has its own key in some countries, and needs Shift in others.
      case LogicalKeyboardKey.equal || LogicalKeyboardKey.add || LogicalKeyboardKey.numpadAdd: go(1);
      case LogicalKeyboardKey.minus || LogicalKeyboardKey.numpadSubtract: go(-1);
      case LogicalKeyboardKey.digit0 || LogicalKeyboardKey.numpad0: value = 1;
      // In France, this key gives a zero only with Shift.
      case _ when event.physicalKey == PhysicalKeyboardKey.digit0: value = 1;
      default: return KeyEventResult.ignored;
    }
    return KeyEventResult.handled;
  }

  /// To the next step in this direction.
  void go(int by) => value = steps[(steps.indexOf(value) + by).clamp(0, steps.length - 1)];

  int get percent => (100 * value).round();

  /// To the step that is closest to it.
  set percent(int next) => value = steps.reduce((one, other) => (100 * other - next).abs() < (100 * one - next).abs() ? other : one);
}

/// What the app runs on.
class AppBinding extends WidgetsFlutterBinding with Enlarging {
  @override
  BinaryMessenger createBinaryMessenger() => Outward(super.createBinaryMessenger());
}

mixin Enlarging on WidgetsBinding {
  @override
  void initInstances() {
    super.initInstances();
    larger.addListener(_onLarger);
  }

  late final _view = _View(platformDispatcher.implicitView!);

  @override
  Widget wrapWithDefaultView(Widget rootWidget) => View(view: _view, child: rootWidget);

  /// Where the mouse was last, in the points of the screen. Nothing while a button is held.
  PointerHoverEvent? _mouse;

  @override
  void handlePointerEvent(PointerEvent event) {
    if (event.kind == PointerDeviceKind.mouse && event is! PointerSignalEvent) _mouse = event is PointerHoverEvent ? event : null;
    super.handlePointerEvent(shrunk(event, larger.value));
  }

  void _onLarger() {
    handleMetricsChanged();
    // Something else is under it now.
    addPostFrameCallback((_) {
      if (_mouse case final mouse?) handlePointerEvent(mouse.copyWith(delta: Offset.zero));
    });
  }
}

/// What the pointer did, in the points of the app. A notch of the wheel stays one.
@visibleForTesting
PointerEvent shrunk(PointerEvent event, double by) => by == 1 ? event : event is PointerPanZoomUpdateEvent
    ? event.copyWith(position: event.position / by, pan: event.pan / by, panDelta: event.panDelta / by)
    : event.copyWith(position: event.position / by, delta: event.delta / by);

class _View implements ui.FlutterView {
  _View(this._real);
  final ui.FlutterView _real;

  @override
  double get devicePixelRatio => _real.devicePixelRatio * larger.value;

  @override
  int get viewId => _real.viewId;
  @override
  ui.PlatformDispatcher get platformDispatcher => _real.platformDispatcher;
  @override
  ui.Display get display => _real.display;
  @override
  ui.ViewConstraints get physicalConstraints => _real.physicalConstraints;
  @override
  Size get physicalSize => _real.physicalSize;
  @override
  ui.ViewPadding get viewInsets => _real.viewInsets;
  @override
  ui.ViewPadding get viewPadding => _real.viewPadding;
  @override
  ui.ViewPadding get systemGestureInsets => _real.systemGestureInsets;
  @override
  ui.ViewPadding get padding => _real.padding;
  @override
  ui.GestureSettings get gestureSettings => _real.gestureSettings;
  @override
  List<ui.DisplayFeature> get displayFeatures => _real.displayFeatures;
  @override
  ui.DisplayCornerRadii? get displayCornerRadii => _real.displayCornerRadii;
  @override
  void render(ui.Scene scene, {Size? size}) => _real.render(scene, size: size);
  @override
  void updateSemantics(ui.SemanticsUpdate update) => _real.updateSemantics(update);
}

/// Tells the system where the text is that somebody writes, so that the small window of a Chinese or
/// Japanese keyboard opens beside it.
@visibleForTesting
class Outward implements BinaryMessenger {
  Outward(this._to);
  final BinaryMessenger _to;

  static const _codec = JSONMethodCodec();

  @override
  Future<ByteData?>? send(String channel, ByteData? message) => _to.send(channel, channel == 'flutter/textinput' && larger.value != 1 ? _enlarged(message) : message);

  ByteData? _enlarged(ByteData? message) {
    final call = _codec.decodeMethodCall(message);
    if (call case MethodCall(method: 'TextInput.setEditableSizeAndTransform', arguments: {'transform': final List<Object?> place} && final Map<Object?, Object?> about)) {
      return _codec.encodeMethodCall(MethodCall(call.method, {
        // The first two of each four are across and down.
        ...about, 'transform': [for (final (i, one) in place.cast<num>().indexed) i % 4 < 2 ? one * larger.value : one],
      }));
    }
    return message;
  }

  @override
  void setMessageHandler(String channel, MessageHandler? handler) => _to.setMessageHandler(channel, handler);

  @override
  // ignore: deprecated_member_use
  Future<void> handlePlatformMessage(String channel, ByteData? data, ui.PlatformMessageResponseCallback? callback) => _to.handlePlatformMessage(channel, data, callback);
}
