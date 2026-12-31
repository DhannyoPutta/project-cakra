// The keys that make all of the window larger or smaller, in the whole app. What comes from outside
// counts in the points of the screen, as it does for the real app.

import 'dart:ui' as ui;

import 'package:cakrawala_app/canvas/canvas.dart';
import 'package:cakrawala_app/canvas/view.dart' show toBoard;
import 'package:cakrawala_app/parts/tabs.dart' show Tab;
import 'package:cakrawala_app/system/larger.dart';
import 'package:cakrawala_app/xterm/xterm.dart' show TerminalView;
import 'package:flutter/gestures.dart';
import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart' hide Canvas;
import 'package:flutter_test/flutter_test.dart';

import '../canvas/bed.dart' show Board;
import '../running.dart';
import '../see.dart';
import '../whole.dart';

class _Binding extends AutomatedTestWidgetsFlutterBinding with Enlarging {}

extension on WidgetTester {
  double get zoom => seen.zoom;
  Offset get middle => toBoard(seen, scene.sizeAbove.center(Offset.zero));
  Size get window => MediaQuery.sizeOf(element(find.byType(Canvas)));

  Future<void> withCtrl(LogicalKeyboardKey key, {bool isMac = false, bool hasShift = false, String? character, PhysicalKeyboardKey? at}) async {
    final ctrl = isMac ? LogicalKeyboardKey.metaLeft : LogicalKeyboardKey.controlLeft;
    await sendKeyDownEvent(ctrl);
    if (hasShift) await sendKeyDownEvent(LogicalKeyboardKey.shiftLeft);
    await sendKeyEvent(key, character: character, physicalKey: at);
    if (hasShift) await sendKeyUpEvent(LogicalKeyboardKey.shiftLeft);
    await sendKeyUpEvent(ctrl);
    await settle(this);
  }

  void point(ui.PointerChange change, Offset at, {int buttons = 0}) => binding.platformDispatcher.onPointerDataPacket!(ui.PointerDataPacket(data: [
    ui.PointerData(viewId: view.viewId, change: change, kind: PointerDeviceKind.mouse, physicalX: at.dx, physicalY: at.dy, buttons: buttons),
  ]));

  /// Where it is on the screen.
  Offset onScreen(Finder what) => getCenter(what) * view.devicePixelRatio * larger.value;

  Future<void> clickOn(Finder what) => clickAt(onScreen(what));

  /// A click as the system tells it, at this place of the screen.
  Future<void> clickAt(Offset at) async {
    point(ui.PointerChange.hover, at);
    await pump();
    point(ui.PointerChange.down, at, buttons: kPrimaryButton);
    point(ui.PointerChange.up, at);
    await settle(this);
  }
}

void main() {
  _Binding();
  tearDown(() => larger.value = 1);

  testWidgets('ctrl with plus, minus and zero goes through the steps', (tester) async {
    final app = Running(tester);
    await app.open();
    expect(tester.window, const Size(1440, 900));
    final zoom = tester.zoom, middle = tester.middle, seen = <double>[];
    for (var i = 0; i < 6; i++) {
      await tester.withCtrl(i.isEven ? LogicalKeyboardKey.equal : i == 1 ? LogicalKeyboardKey.add : LogicalKeyboardKey.numpadAdd, at: i == 1 ? PhysicalKeyboardKey.bracketRight : null);
      seen.add(larger.value);
    }
    expect(seen, [1.1, 1.25, 1.5, 1.75, 2, 2]);
    expect(tester.window, const Size(720, 450));
    expect(MediaQuery.devicePixelRatioOf(tester.element(find.byType(Canvas))), 2);
    expect(tester.zoom, zoom, reason: 'the board has its own');
    expect((tester.middle - middle).distance, lessThan(20), reason: 'what one looks at stays');
    await see(tester, 'larger 200');
    await tester.withCtrl(LogicalKeyboardKey.digit0);
    expect(larger.value, 1);
    for (final (i, wanted) in [0.9, 0.8, 0.8].indexed) {
      await tester.withCtrl(i == 1 ? LogicalKeyboardKey.numpadSubtract : LogicalKeyboardKey.minus);
      expect(larger.value, wanted);
    }
    await see(tester, 'larger 80');
    expect(tester.window, const Size(1800, 1125));
    await tester.withCtrl(LogicalKeyboardKey.numpad0);
    expect((larger.value, tester.window, tester.zoom), (1, const Size(1440, 900), zoom));
    await app.close();
  });

  testWidgets('without ctrl, and with more keys, they mean what they did before', (tester) async {
    final app = Running(tester);
    await app.open();
    await tester.clickCard('daily');
    final zoom = tester.zoom;
    await tester.sendKeyEvent(LogicalKeyboardKey.equal, character: '+');
    await settle(tester);
    expect(tester.zoom, greaterThan(zoom));
    await tester.sendKeyDownEvent(LogicalKeyboardKey.altLeft);
    await tester.withCtrl(LogicalKeyboardKey.equal);
    await tester.withCtrl(LogicalKeyboardKey.digit0);
    await tester.sendKeyUpEvent(LogicalKeyboardKey.altLeft);
    await tester.withCtrl(LogicalKeyboardKey.equal, isMac: true);
    expect(larger.value, 1);
    // In France, the zero needs Shift.
    larger.value = 1.5;
    await tester.withCtrl(LogicalKeyboardKey.digit0, at: PhysicalKeyboardKey.digit0);
    expect(larger.value, 1);
    await app.close();
  });

  testWidgets('on a mac it is cmd', (tester) async {
    final app = Running(tester);
    await app.open();
    await tester.withCtrl(LogicalKeyboardKey.equal);
    expect(larger.value, 1);
    await tester.withCtrl(LogicalKeyboardKey.equal, isMac: true);
    expect(larger.value, 1.1);
    await app.close();
  }, variant: TargetPlatformVariant.only(TargetPlatform.macOS));

  testWidgets('the mouse and the menus are at the right places', (tester) async {
    final app = Running(tester);
    await app.open();
    Offset? usual;
    for (final (size, way) in [(1.0, 1), (0.8, -1), (1.5, 1)]) {
      larger.value = size;
      await settle(tester);
      final button = find.bySemanticsLabel('Open another project').first;
      await tester.clickOn(button);
      final choose = find.text('Choose a folder…');
      expect(choose, findsOneWidget, reason: '$size');
      final beside = tester.getTopLeft(choose) - tester.getBottomLeft(button);
      expect((beside - (usual ??= beside)).distance, lessThan(1), reason: '$size');
      final before = app.fake.asked.length;
      await tester.clickOn(choose);
      expect(app.fake.asked.length, before + 1);
      // A card that is dragged follows the mouse.
      await tester.clickOn(find.text('See all'));
      final from = tester.gripOf('daily'), was = tester.placeOf('daily');
      final ratio = tester.view.devicePixelRatio * size;
      tester.point(ui.PointerChange.hover, from * ratio);
      tester.point(ui.PointerChange.down, from * ratio, buttons: kPrimaryButton);
      for (var i = 1; i <= 4; i++) {
        tester.point(ui.PointerChange.move, from * ratio + Offset(0, 20.0 * i * way), buttons: kPrimaryButton);
        await tester.pump();
      }
      tester.point(ui.PointerChange.up, from * ratio + Offset(0, 80.0 * way));
      await settle(tester);
      expect(tester.placeOf('daily').dy - was.dy, closeTo(way * 80 / ratio / tester.zoom, 11), reason: '$size');
    }
    await app.close();
  });

  testWidgets('what is under the mouse is known without moving it', (tester) async {
    final app = Running(tester), over = <bool>[];
    await app.start();
    await tester.pumpWidget(Align(alignment: Alignment.topLeft, child: MouseRegion(
      onEnter: (_) => over.add(true), onExit: (_) => over.add(false), child: const SizedBox(width: 100, height: 100),
    )));
    tester.point(ui.PointerChange.hover, const Offset(150, 50));
    await tester.pump();
    expect(over, isEmpty);
    larger.value = 2;
    await tester.pump();
    await tester.pump();
    expect(over, [true]);
    larger.value = 1;
    await tester.pump();
    await tester.pump();
    expect(over, [true, false]);
    await app.close();
  });

  testWidgets('a program in the terminal keeps the keys that it knows, and the rest is for the window', (tester) async {
    final app = Running(tester);
    await app.start();
    app.core.door.say('row', {...rowOf([tabOf(1, 'cafe')]), 'has_terminal': true});
    await settle(tester);
    app.core.door.say('state', cafeWith());
    await settle(tester);
    await tester.hit(tab('Terminal'));
    await tester.hit(find.byType(TerminalView));
    List<Object?> typed() => [for (final said in app.core.door.to('/terminal/keys')) (said as Map)['text']];
    expect(typed(), isEmpty);
    // The sign that takes back in many editors.
    await tester.withCtrl(LogicalKeyboardKey.minus, hasShift: true, character: '_');
    expect(typed(), [String.fromCharCode(0x1f)]);
    expect(larger.value, 1);
    await tester.withCtrl(LogicalKeyboardKey.equal);
    await tester.withCtrl(LogicalKeyboardKey.equal);
    expect((typed().length, larger.value), (1, 1.25));
    await tester.withCtrl(LogicalKeyboardKey.minus);
    await tester.withCtrl(LogicalKeyboardKey.digit0);
    expect((typed().length, larger.value), (1, 1));
    await app.close();
  });

  testWidgets('all of it has room in every size', (tester) async {
    final app = Running(tester);
    await app.open();
    await tester.clickCard('daily');
    for (final size in steps) {
      larger.value = size;
      await settle(tester);
      for (final name in ['Result', 'Code', 'Setup', 'Output', 'History']) {
        final one = tab(name);
        if (one.hitTestable().evaluate().isEmpty) continue;
        await tester.clickOn(one);
        expect((tester.widget(one) as Tab).isOn, isTrue, reason: '$name at $size');
        expect(tester.takeException(), isNull, reason: '$name at $size');
      }
    }
    await app.close();
  });

  test('two fingers on a touchpad move as far as they do on the screen', () {
    const pan = PointerPanZoomUpdateEvent(position: Offset(30, 60), pan: Offset(15, 0), panDelta: Offset(6, 3), scale: 1.5);
    final now = shrunk(pan, 1.5) as PointerPanZoomUpdateEvent;
    expect((now.position, now.pan, now.panDelta, now.scale), (const Offset(20, 40), const Offset(10, 0), const Offset(4, 2), 1.5));
    const wheel = PointerScrollEvent(position: Offset(30, 60), scrollDelta: Offset(0, 53));
    expect((shrunk(wheel, 1.5) as PointerScrollEvent).scrollDelta, const Offset(0, 53), reason: 'one notch stays one');
  });

  test('the system hears where a letter is being written', () async {
    final sent = <MethodCall>[], heard = _Heard((_, bytes) => sent.add(const JSONMethodCodec().decodeMethodCall(bytes)));
    final channel = MethodChannel('flutter/textinput', const JSONMethodCodec(), Outward(heard));
    larger.value = 1.5;
    final place = Matrix4.translationValues(100, 40, 0);
    await channel.invokeMethod<void>('TextInput.setEditableSizeAndTransform', {'width': 90.0, 'height': 20.0, 'transform': place.storage});
    await channel.invokeMethod<void>('TextInput.setCaretRect', {'x': 1.0, 'y': 2.0, 'width': 3.0, 'height': 4.0});
    final now = Matrix4.fromList(((sent.first.arguments as Map)['transform'] as List).cast<num>().map((one) => one.toDouble()).toList());
    expect(MatrixUtils.transformPoint(now, const Offset(10, 20)), const Offset(165, 90));
    expect((sent.first.arguments as Map)['width'], 90);
    expect((sent.last.arguments as Map)['x'], 1);
  });
}

class _Heard implements BinaryMessenger {
  _Heard(this.hear);
  final void Function(String channel, ByteData? bytes) hear;

  @override
  Future<ByteData?> send(String channel, ByteData? message) async {
    hear(channel, message);
    return const JSONMethodCodec().encodeSuccessEnvelope(null);
  }

  @override
  void setMessageHandler(String channel, MessageHandler? handler) {}

  @override
  Future<void> handlePlatformMessage(String channel, ByteData? data, ui.PlatformMessageResponseCallback? callback) async {}
}
