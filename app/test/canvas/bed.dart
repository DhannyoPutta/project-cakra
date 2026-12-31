// A canvas whose cards can be moved and chosen, and what the tests ask it and do with it.

import 'dart:ui' as ui show Image;

import 'package:cakrawala_app/canvas/canvas.dart';
import 'package:cakrawala_app/canvas/cards.dart';
import 'package:cakrawala_app/canvas/scene.dart';
import 'package:cakrawala_app/canvas/view.dart';
import 'package:cakrawala_app/look/wear.dart';
import 'package:flutter/gestures.dart';
import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart' hide Canvas, Flow, View;
import 'package:flutter_test/flutter_test.dart';

import '../see.dart';
import 'made_up.dart';

class Bed extends StatefulWidget {
  const Bed({
    super.key, required this.flow, this.telling, this.editing, this.turning, this.onFold, this.face, this.pictures = const {}, this.colours = const {},
    this.chosen, this.isFixed = false, this.air = 0,
  });
  final Flow flow;
  final Telling? telling;
  final Editing? editing;
  final Turning? turning;
  final ValueChanged<String>? onFold;
  final Widget Function(BuildContext context, Card card)? face;
  final Map<String, ui.Image> pictures;

  /// Which wires have a colour before somebody picks one.
  final Map<Wire, String> colours;
  final String? chosen;

  /// Nobody can move the cards.
  final bool isFixed;

  /// Around the canvas.
  final double air;

  @override
  State<Bed> createState() => BedState();
}

class BedState extends State<Bed> {
  late var places = widget.flow.places;
  late var chosen = widget.chosen;
  var isSnapping = true;

  @override
  void didUpdateWidget(Bed old) {
    super.didUpdateWidget(old);
    if (old.flow != widget.flow) places = widget.flow.places;
  }

  late var colours = widget.colours;
  void colour(Wire wire, String? colour) => setState(() => colours = {...colours, wire: ?colour}..removeWhere((one, _) => one == wire && colour == null));

  void choose(String? name) => setState(() => chosen = name);

  @override
  Widget build(BuildContext context) => ColoredBox(
    color: Look.of(context).colours.page,
    child: Padding(
      padding: EdgeInsets.all(widget.air),
      child: Canvas(
        cards: widget.flow.cards, wires: widget.flow.wires, colours: colours, places: places, chosen: chosen, onChoose: choose, onUnchoose: () => choose(null),
        onPlace: widget.isFixed ? null : (name, at) => setState(() => places = {...places, name: at}),
        isSnapping: isSnapping, onSnap: (isOn) => setState(() => isSnapping = isOn), tidyWords: 'Tidy up', onTidy: () => setState(() => places = widget.flow.places),
        telling: widget.telling, editing: widget.editing, turning: widget.turning, onFold: widget.onFold, face: widget.face, pictures: widget.pictures,
      ),
    ),
  );
}

extension Board on WidgetTester {
  Scene get scene => state<CanvasState>(find.byType(Canvas)).scene;
  BedState get bed => state<BedState>(find.byType(Bed));
  View get seen => scene.view;
  Offset placeOf(String name) => scene.placeOf(name);

  /// Where the canvas is in the window.
  Offset get corner => getTopLeft(find.byType(Canvas));

  /// A place of the board, in the window.
  Offset inWindow(Offset at) => corner + toWindow(seen, at);
  Rect boxOf(String name) => boxInWindow(seen, scene.placeOf(name) & scene.byName[name]!.size).shift(corner);

  /// The middle of the head of a card, in the window.
  Offset gripOf(String name) => boxOf(name).topCenter + const Offset(0, 12);

  /// The words of the card that has the keyboard.
  String? get focused => FocusManager.instance.primaryFocus?.debugLabel;

  Future<void> key(LogicalKeyboardKey which, {bool isShift = false}) async {
    if (isShift) await sendKeyDownEvent(LogicalKeyboardKey.shiftLeft);
    await sendKeyEvent(which);
    if (isShift) await sendKeyUpEvent(LogicalKeyboardKey.shiftLeft);
    await pump();
  }

  Future<TestGesture> grab(Offset at, {int buttons = kPrimaryButton}) => startGesture(at, kind: PointerDeviceKind.mouse, buttons: buttons);

  Future<void> click(Offset at) async {
    final hand = await grab(at);
    await hand.up();
    await pump();
  }

  /// In steps, as a hand does it. It holds on at the end.
  Future<TestGesture> dragTo(Offset from, Offset to) async {
    final hand = await grab(from);
    for (final part in [0.3, 0.7, 1.0]) {
      await hand.moveTo(Offset.lerp(from, to, part)!);
      await pump();
    }
    return hand;
  }

  Future<void> wheel(Offset at, Offset by, {PointerDeviceKind kind = PointerDeviceKind.mouse}) async {
    final pointer = TestPointer(9, kind)..hover(at);
    await sendEventToBinding(pointer.scroll(by));
    await pump();
  }

  Future<void> open(Bed bed, {String theme = 'dark', Size size = const Size(1440, 900)}) async {
    await show(this, bed, theme: theme, size: size);
    await pump();
  }
}
