// The hand of somebody who marks words with the mouse and copies them.

import 'package:flutter/foundation.dart';
import 'package:flutter/gestures.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';

/// Gives what was copied last.
String? Function() clipboard(WidgetTester tester) {
  String? copied;
  tester.binding.defaultBinaryMessenger.setMockMethodCallHandler(SystemChannels.platform, (call) async {
    if (call.method == 'Clipboard.setData') copied = (call.arguments as Map)['text'] as String;
    return null;
  });
  addTearDown(() => tester.binding.defaultBinaryMessenger.setMockMethodCallHandler(SystemChannels.platform, null));
  return () => copied;
}

/// From the first letter of one text to the last of another.
Future<void> mark(WidgetTester tester, Finder from, Finder to) async {
  // Else it could be the second click at one place.
  await tester.pump(const Duration(milliseconds: 400));
  final hand = await tester.startGesture(tester.getTopLeft(from) + const Offset(0.5, 5), kind: PointerDeviceKind.mouse);
  await tester.pump();
  await hand.moveBy(const Offset(12, 2));
  await tester.pump();
  await hand.moveTo(tester.getBottomRight(to) - const Offset(0.5, 2));
  await tester.pump();
  await hand.up();
  await hand.removePointer();
  await tester.pump();
}

Future<void> copy(WidgetTester tester) async {
  final held = defaultTargetPlatform == TargetPlatform.macOS ? LogicalKeyboardKey.metaLeft : LogicalKeyboardKey.controlLeft;
  await tester.sendKeyDownEvent(held);
  await tester.sendKeyEvent(LogicalKeyboardKey.keyC);
  await tester.sendKeyUpEvent(held);
  await tester.pump();
}
