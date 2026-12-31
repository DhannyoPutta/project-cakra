// Wires, menus, stories, settings and charts on the canvas.

import 'package:cakrawala_app/canvas/canvas.dart';
import 'package:cakrawala_app/canvas/cards.dart';
import 'package:cakrawala_app/canvas/room.dart';
import 'package:cakrawala_app/canvas/tidy.dart';
import 'package:cakrawala_app/canvas/wire_bar.dart';
import 'package:cakrawala_app/look/wear.dart';
import 'package:cakrawala_app/parts/button.dart';
import 'package:cakrawala_app/parts/far.dart';
import 'package:cakrawala_app/parts/hint.dart';
import 'package:cakrawala_app/parts/press.dart';
import 'package:flutter/gestures.dart';
import 'package:flutter/semantics.dart';
import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart' hide Canvas, Flow, View;
import 'package:flutter_test/flutter_test.dart';

import '../cafe.dart';
import '../see.dart';
import 'bed.dart';
import 'made_up.dart' show Flow, madeUp;

Flow cafeFlow({bool isOpen = false, bool hasChart = false}) {
  final (:cards, :wires) = cafe();
  final all = [
    for (final card in cards) card.copy(isOpen: isOpen && card.knobs.isNotEmpty),
    if (hasChart) Card(name: 'cups', kind: 'Cups per day', inputs: const [], results: const [], foot: (mark: '', tone: null, text: '', seconds: null), chart: const Size(300, 200)),
  ];
  final lines = [...wires, if (hasChart) (from: 'daily', result: 'output', to: 'cups', input: null, label: null)];
  return (cards: all, wires: lines, places: roomFor(all, tidy([for (final card in all) folded(card)], lines)));
}

class Heard {
  final all = <String>[];

  /// Whoever keeps the colours, as the core does.
  void Function(Wire wire, String? colour)? onColour;
  Editing editing({Menu? menu, List<Widget> buttons = const []}) => Editing(
    onConnect: (from, to, at) => all.add('${from.step}.${from.result} to $to'), onPull: (from, at) => all.add('${from.step}.${from.result} out at $at'),
    onCut: (wire) => all.add('cut ${wire.from} ${wire.to}'), buttons: buttons, menu: menu, onCloseMenu: () => all.add('close'),
    onColour: (wire, colour) {
      all.add('${wire.from} to ${wire.to} is $colour');
      onColour?.call(wire, colour);
    },
  );
}

extension on WidgetTester {
  /// A place on the wire, beside its middle, where the bar is not.
  Offset onWire(Wire wire) {
    final points = scene.ways[wire]!.points;
    return inWindow(Offset.lerp(points.first.at, points.last.at, 0.4)!);
  }

  /// One of the colours on the bar of a wire.
  Finder dot(String name) => find.byWidgetPredicate((one) => one is Hint && one.words == name);

  /// Whether this colour is on the wire, a little beside its middle.
  Future<bool> isPainted(Wire wire, Color colour) async {
    final middle = inWindow(middleOf(scene.ways[wire]!.points));
    return (await coloursIn(this, Rect.fromCenter(center: middle, width: 40, height: 12))).contains(colour);
  }

  /// The point of a result, in the window.
  Offset pointOf(String step, String result) => inWindow(scene.startOf((step: step, result: result)));
}

void main() {
  for (final theme in ['dark', 'light']) {
    testWidgets('how all of it looks, $theme', (tester) async {
      final heard = Heard();
      final flow = cafeFlow(isOpen: true, hasChart: true);
      final stories = {'daily': 'Adds the sales of each day, so that the forecast has one number for each day and not one for each sale.'};
      Bed bed({Menu? menu}) => Bed(
        flow: flow, chosen: 'forecast', telling: (stories: stories, isOn: true, onTurn: (_) {}, onOpen: (_) {}), onFold: (_) {},
        editing: heard.editing(buttons: [Button('New step', isLow: true, onPress: () {})], menu: menu),
        face: (_, card) => Builder(builder: (context) => Center(child: Text(Far.of(context) ? '' : 'the chart of ${card.kind}', style: Look.of(context).words()))),
      );
      await tester.open(bed(), theme: theme);
      await tester.pump(const Duration(seconds: 1));
      await see(tester, 'all-$theme');
      await tester.key(LogicalKeyboardKey.tab);
      await tester.key(LogicalKeyboardKey.tab);
      await tester.key(LogicalKeyboardKey.tab);
      final hand = await tester.dragTo(tester.pointOf('forecast', 'cups'), tester.boxOf('shopping').center + const Offset(0, 100));
      await see(tester, 'pulling-$theme');
      await hand.up();
      await tester.pump();
      final wire = flow.wires.firstWhere((wire) => wire.from == 'daily' && wire.to == 'forecast');
      tester.scene.picked = wire;
      await tester.open(bed(menu: (at: const Offset(80, 500), from: (step: 'daily', result: 'output'), isWide: false, content: const SizedBox(height: 120, child: Text('What does it?')))), theme: theme);
      await see(tester, 'menu-$theme');
      final held = await tester.dragTo(tester.gripOf('forecast'), tester.gripOf('forecast') + const Offset(130, 63));
      await see(tester, 'held-$theme');
      await held.up();
      await tester.pump();
      tester.scene.zoomBy(0.4);
      await tester.pump(const Duration(seconds: 1));
      await tester.pump();
      await see(tester, 'far-$theme');
      expect(tester.takeException(), null);
    });
  }

  testWidgets('a wire is pulled out of a result, to a card or to an empty place', (tester) async {
    final heard = Heard();
    await tester.open(Bed(flow: cafeFlow(), editing: heard.editing()));
    final from = tester.pointOf('daily', 'output');
    var hand = await tester.dragTo(from, tester.boxOf('shopping').center);
    expect([tester.scene.target, tester.scene.closed.contains('sales')], ['shopping', true]);
    await hand.up();
    await tester.pump();
    // One result can feed as many as one likes.
    hand = await tester.dragTo(from, tester.boxOf('chart').center);
    await hand.up();
    expect([for (final one in heard.all) if (one != 'close') one], ['daily.output to shopping', 'daily.output to chart']);
    heard.all.clear();
    final empty = tester.boxOf('sales').center + const Offset(0, 250);
    hand = await tester.dragTo(from, empty);
    expect(tester.scene.loose, hasLength(1));
    await hand.up();
    await tester.pump();
    expect([heard.all.last, tester.scene.loose], [startsWith('daily.output out at '), isEmpty]);
    heard.all.clear();
    // Not back to where its data comes from, which would go round in circles.
    hand = await tester.dragTo(from, tester.boxOf('sales').center);
    await hand.up();
    expect(heard.all, ['close']);
    // Escape ends it too, and a click on the point only chooses the card.
    hand = await tester.dragTo(from, empty);
    await tester.key(LogicalKeyboardKey.escape);
    await hand.up();
    expect(heard.all, ['close', 'close']);
    await tester.click(from);
    expect(tester.bed.chosen, 'daily');
    await tester.pump(const Duration(seconds: 1));
  });

  testWidgets('a wire is picked with a click, and removed with a button or a key', (tester) async {
    final heard = Heard(), flow = cafeFlow();
    await tester.open(Bed(flow: flow, editing: heard.editing()));
    final wire = flow.wires.firstWhere((wire) => wire.from == 'sales');
    Offset onWire() => tester.inWindow(Offset.lerp(tester.scene.ways[wire]!.points.first.at, tester.scene.ways[wire]!.points.last.at, 0.4)!);
    await tester.click(onWire());
    expect([tester.scene.picked, find.text('Remove wire')], [wire, findsOne]);
    await tester.key(LogicalKeyboardKey.delete);
    await tester.tap(find.text('Remove wire'));
    expect(heard.all.where((one) => one.startsWith('cut')), ['cut sales daily', 'cut sales daily']);
    await tester.key(LogicalKeyboardKey.escape);
    expect([tester.scene.picked, find.text('Remove wire')], [null, findsNothing]);
    await tester.click(onWire());
    await tester.click(tester.gripOf('daily'));
    expect(tester.scene.picked, null);
  });

  testWidgets('a wire gets a colour on its bar, and looks as usual again', (tester) async {
    final heard = Heard(), flow = cafeFlow(), wire = flow.wires.firstWhere((wire) => wire.from == 'daily' && wire.to == 'forecast');
    heard.onColour = (wire, colour) => tester.bed.colour(wire, colour);
    await tester.open(Bed(flow: flow, editing: heard.editing()));
    final canvas = Look.of(tester.element(find.byType(Canvas))).canvas;
    expect([await tester.isPainted(wire, canvas.wire), await tester.isPainted(wire, canvas.wires['teal']!)], [true, false]);
    await tester.click(tester.onWire(wire));
    // The bar is below the middle of the wire, and says that nobody picked a colour.
    final middle = tester.inWindow(middleOf(tester.scene.ways[wire]!.points)), bar = tester.getRect(find.byType(WireBar));
    expect([bar.top - middle.dy, bar.center.dx - middle.dx], [closeTo(14, 0.5), closeTo(0, 0.5)]);
    expect(tester.widget<WireBar>(find.byType(WireBar)).colour, null);
    for (final name in ['As usual', 'Blue', 'Teal', 'Purple', 'Pink', 'Orange']) {
      expect(tester.dot(name), findsOne, reason: name);
    }
    await tester.tap(tester.dot('Teal'));
    await tester.pump();
    expect([heard.all.last, tester.scene.picked], ['daily to forecast is teal', wire]);
    expect(await tester.isPainted(wire, canvas.wires['teal']!), true);
    // Not twice, because it has that one already.
    final count = heard.all.length;
    await tester.tap(tester.dot('Teal'));
    expect(heard.all, hasLength(count));
    await tester.tap(tester.dot('As usual'));
    await tester.pump();
    expect([heard.all.last, tester.bed.colours], ['daily to forecast is null', isEmpty]);
    // A click elsewhere takes the bar away.
    await tester.click(tester.boxOf('sales').center + const Offset(0, 250));
    expect(find.byType(WireBar), findsNothing);
    expect(await tester.isPainted(wire, canvas.wire), true);
    await tester.pump(const Duration(seconds: 1));
  });

  testWidgets('the bar of a wire can be used with the keyboard and by whoever hears it', (tester) async {
    final hears = tester.ensureSemantics(), heard = Heard(), flow = cafeFlow(), wire = flow.wires.firstWhere((wire) => wire.from == 'sales');
    heard.onColour = (wire, colour) => tester.bed.colour(wire, colour);
    await tester.open(Bed(flow: flow, editing: heard.editing()));
    await tester.click(tester.onWire(wire));
    expect(find.bySemanticsLabel('The wire from sales to daily. Tab goes to its colours. Delete removes it.'), findsOne);
    // It is the next one after the board.
    await tester.key(LogicalKeyboardKey.tab);
    expect(find.ancestor(of: find.byWidget(FocusManager.instance.primaryFocus!.context!.widget), matching: find.byType(WireBar)), findsOne);
    await tester.key(LogicalKeyboardKey.arrowRight);
    await tester.key(LogicalKeyboardKey.arrowRight);
    expect(heard.all.sublist(heard.all.length - 2), ['sales to daily is blue', 'sales to daily is teal']);
    SemanticsNode node(String label) => tester.getSemantics(find.bySemanticsLabel(label));
    expect(node('Colour of the wire').value, 'Teal');
    expect(node('Teal'), isSemantics(label: 'Teal', isChecked: true, isInMutuallyExclusiveGroup: true, hasTapAction: true));
    expect(node('As usual'), isSemantics(label: 'As usual', isChecked: false, isInMutuallyExclusiveGroup: true, hasTapAction: true));
    await tester.key(LogicalKeyboardKey.tab);
    await tester.key(LogicalKeyboardKey.enter);
    expect(heard.all.last, 'cut sales daily');
    await tester.click(tester.onWire(wire));
    expect(find.bySemanticsLabel('The wire from sales to daily, teal. Tab goes to its colours. Delete removes it.'), findsOne);
    await tester.key(LogicalKeyboardKey.tab);
    await tester.key(LogicalKeyboardKey.escape);
    expect([find.byType(WireBar).evaluate(), tester.focused], [isEmpty, 'board']);
    await tester.pump(const Duration(seconds: 1));
    hears.dispose();
  });

  testWidgets('the wire of a chart can have a colour, but it stays', (tester) async {
    final heard = Heard(), flow = cafeFlow(hasChart: true), wire = flow.wires.last;
    await tester.open(Bed(flow: flow, editing: heard.editing()));
    await tester.click(tester.onWire(wire));
    expect([tester.scene.picked, find.text('Remove wire')], [wire, findsNothing]);
    await tester.key(LogicalKeyboardKey.delete);
    expect(heard.all.where((one) => one.startsWith('cut')), isEmpty);
    await tester.tap(tester.dot('Pink'));
    expect(heard.all.last, 'daily to cups is pink');
    await tester.pump(const Duration(seconds: 1));
  });

  testWidgets('a wire with a colour can still be told as picked, as one of the chosen card, and as calm', (tester) async {
    final flow = cafeFlow(), wire = flow.wires.firstWhere((wire) => wire.from == 'daily' && wire.to == 'forecast'), heard = Heard();
    await tester.open(Bed(flow: flow, colours: {wire: 'blue'}, editing: heard.editing()));
    final canvas = Look.of(tester.element(find.byType(Canvas))).canvas, blue = canvas.wires['blue']!;
    // How many pixels high the line is right beside its arrow, wherever it has all of its colour.
    Future<int> thick(Color colour) async {
      final middle = tester.inWindow(middleOf(tester.scene.ways[wire]!.points));
      var most = 0;
      for (var x = -20.0; x < -8; x++) {
        var count = 0;
        for (var y = -12.0; y < 12; y++) {
          if ((await coloursIn(tester, Rect.fromLTWH(middle.dx.floor() + x, middle.dy.floor() + y, 1, 1))).contains(colour)) count++;
        }
        if (count > most) most = count;
      }
      return most;
    }
    final plain = await thick(blue);
    expect(plain, greaterThan(0));
    tester.bed.choose('forecast');
    await tester.pump();
    final own = await thick(blue);
    tester.scene.picked = wire;
    await tester.pump();
    expect([own, await thick(blue)], everyElement(greaterThan(plain)));
    tester.scene.picked = null;
    tester.bed.choose('sales');
    await tester.pump();
    expect(await thick(blue), 0);
    await tester.pump(const Duration(seconds: 1));
  });

  for (final theme in ['dark', 'light']) {
    testWidgets('how wires with colours look, $theme', (tester) async {
      final flow = cafeFlow(hasChart: true), heard = Heard(), wires = flow.wires;
      Wire wire(String from, String to) => wires.firstWhere((wire) => wire.from == from && wire.to == to);
      final colours = {wire('daily', 'chart'): 'teal', wire('daily', 'cups'): 'purple', wire('forecast', 'shopping'): 'orange', wire('sales', 'daily'): 'blue'};
      await tester.open(Bed(
        flow: flow, editing: heard.editing(), colours: colours,
        face: (_, card) => Builder(builder: (context) => Center(child: Text(card.kind, style: Look.of(context).words()))),
      ), theme: theme, size: const Size(1200, 640));
      await tester.pump(const Duration(seconds: 1));
      await see(tester, 'wires-$theme');
      await tester.click(tester.onWire(wire('daily', 'forecast')));
      await see(tester, 'wires-bar-$theme');
      tester.bed.colour(wire('daily', 'forecast'), 'pink');
      await tester.key(LogicalKeyboardKey.tab);
      await see(tester, 'wires-picked-$theme');
      tester.scene.picked = null;
      tester.bed.choose('forecast');
      await tester.pump();
      await see(tester, 'wires-chosen-$theme');
      expect(tester.takeException(), null);
      await tester.pump(const Duration(seconds: 1));
    });
  }

  testWidgets('without somebody who edits, wires are only there to look at', (tester) async {
    final flow = cafeFlow();
    await tester.open(Bed(flow: flow));
    final points = tester.scene.ways[flow.wires.firstWhere((wire) => wire.from == 'sales')]!.points;
    await tester.click(tester.inWindow(Offset.lerp(points.first.at, points.last.at, 0.4)!));
    expect(tester.scene.picked, null);
    final home = tester.placeOf('daily'), hand = await tester.dragTo(tester.pointOf('daily', 'output') - const Offset(4, 0), tester.pointOf('daily', 'output') + const Offset(96, 0));
    await hand.up();
    await tester.pump();
    expect(tester.placeOf('daily'), isNot(home));
  });

  testWidgets('a menu lies where the wire was let go, inside of the board, and Escape closes it', (tester) async {
    final heard = Heard();
    Bed bed(Offset? at) => Bed(flow: cafeFlow(), editing: heard.editing(menu: (at: at, from: null, isWide: false, content: SizedBox(height: 100, child: Press(about: 'One', onPress: () {}, builder: (_, _) => const Text('One'))))));
    await tester.open(bed(const Offset(300, 300)));
    Rect menu() => tester.getRect(find.ancestor(of: find.text('One'), matching: find.byType(Container)).first);
    expect(menu().topLeft, within(distance: 0.01, from: tester.inWindow(const Offset(300, 300))));
    expect(menu().width, 280);
    // It goes along, and stays inside.
    tester.scene.look((at: tester.seen.at + const Offset(40, 0), zoom: tester.seen.zoom));
    await tester.pump();
    expect(menu().left, closeTo(tester.inWindow(const Offset(300, 300)).dx, 0.01));
    await tester.open(bed(const Offset(9000, 9000)));
    final board = tester.getRect(find.byType(Canvas));
    expect([board.right - menu().right, board.bottom - menu().bottom], [8, 8]);
    await tester.open(bed(null));
    expect(menu().left - board.left, 12);
    // The wheel over it is not for the board.
    final before = tester.seen;
    await tester.wheel(menu().center, const Offset(0, 120));
    expect(tester.seen, before);
    for (var i = 0; i < 40 && Focus.of(tester.element(find.text('One'))).hasPrimaryFocus == false; i++) {
      await tester.key(LogicalKeyboardKey.tab);
    }
    expect(Focus.of(tester.element(find.text('One'))).hasPrimaryFocus, true, reason: 'nobody gets there without a mouse');
    heard.all.clear();
    await tester.key(LogicalKeyboardKey.keyF);
    expect(tester.seen, before, reason: 'keys in a menu are not for the board');
    await tester.key(LogicalKeyboardKey.escape);
    expect([heard.all, tester.focused], [['close'], 'board']);
    await tester.pump(const Duration(seconds: 1));
  });

  testWidgets('a story opens with a click, and the layer can be turned off', (tester) async {
    final opened = <String>[], turned = <bool>[];
    await tester.open(Bed(flow: cafeFlow(), telling: (stories: const {'daily': 'Adds the sales.'}, isOn: true, onTurn: turned.add, onOpen: opened.add)));
    await tester.click(tester.inWindow(tester.scene.notes['daily']!.center));
    expect([opened, tester.bed.chosen], [['daily'], null]);
    await tester.tap(find.text('Stories: on'));
    expect(turned, [false]);
  });

  testWidgets('the middle button moves the board and clicks nothing', (tester) async {
    final opened = <String>[], heard = Heard();
    await tester.open(Bed(flow: cafeFlow(), editing: heard.editing(), telling: (stories: const {'daily': 'Adds the sales.'}, isOn: true, onTurn: (_) {}, onOpen: opened.add)));
    Future<void> press(Offset at) async {
      final hand = await tester.grab(at, buttons: kMiddleMouseButton);
      await hand.up();
      await tester.pump();
    }
    await press(tester.inWindow(tester.scene.notes['daily']!.center));
    expect(opened, isEmpty);
    final way = tester.scene.ways.values.first.points, wire = tester.inWindow(middleOf(way));
    await press(wire);
    expect(tester.scene.picked, null);
    await tester.click(wire);
    final picked = tester.scene.picked;
    expect(picked, isNotNull);
    await press(tester.inWindow(tester.scene.notes['daily']!.center));
    expect(tester.scene.picked, picked);
  });

  testWidgets('the line that opens the settings gets stronger words under the pointer', (tester) async {
    await tester.open(Bed(flow: cafeFlow(), onFold: (_) {}));
    final (:top, :height) = foldOf(tester.scene.byName['forecast']!)!;
    final colours = Look.of(tester.element(find.byType(Canvas))).colours;
    // Only the words at the left, because the number of changes at the right is always strong.
    final words = Rect.fromLTWH(24, top + 4, 60, height - 8).shift(tester.inWindow(tester.placeOf('forecast')));
    final calm = brightest(await coloursIn(tester, words));
    final mouse = await tester.createGesture(kind: PointerDeviceKind.mouse);
    await mouse.addPointer(location: words.center);
    await mouse.moveTo(words.center + const Offset(1, 0));
    await tester.pump();
    final over = await coloursIn(tester, words);
    expect(over, contains(colours.hover));
    expect(brightest(over), greaterThan(calm + 0.1));
    await see(tester, 'over the settings');
    await mouse.moveTo(Offset.zero);
    await tester.pump();
    expect(brightest(await coloursIn(tester, words)), calm);
  });

  testWidgets('settings open with a click or a key, and a second quick click is not for what is there now', (tester) async {
    final folds = <String>[];
    await tester.open(Bed(flow: cafeFlow(), onFold: folds.add));
    final (:top, height: _) = foldOf(tester.scene.byName['forecast']!)!;
    final line = tester.inWindow(tester.placeOf('forecast') + Offset(60, top + 15));
    await tester.click(line);
    await tester.click(line);
    expect([folds, tester.bed.chosen], [['forecast'], null]);
    await tester.pump(const Duration(milliseconds: 500));
    await tester.click(line);
    expect(folds, ['forecast', 'forecast']);
    await tester.pump(const Duration(milliseconds: 500));
    // A drag by that line moves the card.
    final hand = await tester.dragTo(line, line + const Offset(30, 30));
    await hand.up();
    expect(folds, hasLength(2));
    await tester.click(tester.gripOf('forecast'));
    await tester.key(LogicalKeyboardKey.keyS);
    expect(folds, hasLength(3));
    await tester.click(tester.gripOf('sales'));
    await tester.key(LogicalKeyboardKey.keyS);
    expect(folds, hasLength(3), reason: 'sales has no settings');
  });

  testWidgets('a chart is dragged and chosen, and what is on it hears a press first', (tester) async {
    var pressed = 0;
    Widget face(BuildContext context, Card card) => Align(alignment: Alignment.topRight, child: SignButton(words: 'Dots', sign: 'm3 3h3', onPress: () => pressed += 1));
    await tester.open(Bed(flow: cafeFlow(hasChart: true), face: face));
    final home = tester.placeOf('cups'), middle = tester.boxOf('cups').center;
    await tester.click(tester.getCenter(find.byType(SignButton).first));
    expect([pressed, tester.bed.chosen], [1, null]);
    await tester.click(middle);
    expect([tester.bed.chosen, tester.focused], ['cups', 'cups']);
    final hand = await tester.dragTo(middle, middle + Offset(0, 100 * tester.seen.zoom));
    expect([tester.scene.held?.name, tester.boxOf('cups').center], ['cups', within(distance: 1, from: middle + Offset(0, 100 * tester.seen.zoom))]);
    await hand.up();
    await tester.pump();
    expect(tester.placeOf('cups') - home, const Offset(0, 100));
    // With the keyboard: first the chart, then what is on it.
    await tester.key(LogicalKeyboardKey.arrowUp);
    expect(tester.placeOf('cups') - home, const Offset(0, 80));
    await tester.key(LogicalKeyboardKey.tab);
    await tester.key(LogicalKeyboardKey.enter);
    expect([pressed, tester.focused], [2, isNot('cups')]);
    // What had the keyboard is not there far away, and the card has it instead.
    tester.scene.zoomBy(0.4);
    await tester.pump(const Duration(milliseconds: 200));
    await tester.pump();
    expect(tester.focused, 'cups');
    expect(find.text('Cups per day'), findsOne);
  });

  testWidgets('the wheel over a list on a chart is for the list until its end', (tester) async {
    Widget face(BuildContext context, Card card) => SingleChildScrollView(child: SizedBox(height: 260, child: Text(card.kind)));
    await tester.open(Bed(flow: cafeFlow(hasChart: true), face: face));
    final before = tester.seen, at = tester.boxOf('cups').center;
    await tester.wheel(at, const Offset(0, 100));
    expect(tester.seen, before);
    await tester.wheel(at, const Offset(0, 100));
    expect(tester.seen, isNot(before));
    await tester.pump(const Duration(seconds: 1));
  });

  testWidgets('a step that runs counts its seconds', (tester) async {
    Flow running(double seconds) {
      final flow = cafeFlow();
      return (cards: [for (final card in flow.cards) card.name == 'daily' ? Card(name: 'daily', kind: 'sql', inputs: card.inputs, results: card.results, foot: (mark: '', tone: 'main', text: 'Running', seconds: seconds)) : card], wires: flow.wires, places: flow.places);
    }

    await tester.open(Bed(flow: running(3)));
    await tester.pump(const Duration(milliseconds: 500));
    await see(tester, 'running');
    await tester.open(Bed(flow: cafeFlow()));
    await tester.pump(const Duration(seconds: 1));
    expect(tester.takeException(), null);
  });

  testWidgets('two hundred cards', (tester) async {
    await tester.open(Bed(flow: madeUp(200, hasKnobs: true)));
    await tester.pump(const Duration(seconds: 2));
    await see(tester, 'many');
  });
}
