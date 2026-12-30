// Settings that somebody changes on a card.

import 'dart:ui' as ui;

import 'package:cakrawala_app/canvas/cards.dart';
import 'package:cakrawala_app/canvas/knobs_on_top.dart';
import 'package:cakrawala_app/knobs/knobs.dart';
import 'package:cakrawala_app/parts/value.dart';
import 'package:cakrawala_app/state.dart' show Knob;
import 'package:flutter/rendering.dart';
import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart' hide Canvas, Flow, View;
import 'package:flutter_test/flutter_test.dart';

import '../see.dart';
import 'bed.dart';
import 'made_up.dart' show noFoot, table;

Knob knob(String name, String takes, String? value, {List<String>? options, bool isSet = false}) => Knob({
  'name': name, 'takes': takes, 'options': options, 'value': value, 'usual': isSet ? null : value, 'is_set': isSet, 'can_go_back': true, 'is_extra': false,
});

final few = [
  knob('days', 'whole', '7', isSet: true), knob('average', 'one_of', 'mean', options: ['mean', 'median']), knob('round_to', 'number', '0.1'),
  knob('skip_holidays', 'switch', 'true'), knob('title', 'text', 'Sales of the week, of the month and of the whole year'), knob('city', 'text', null),
];
final many = [for (var i = 1; i <= 13; i++) knob('n$i', 'whole', '$i')];

Card cardWith(String name, List<Knob> knobs) => Card(name: name, kind: 'python', inputs: [table('daily')], results: [table('output')], foot: noFoot, knobs: knobs, isOpen: true);

/// Keeps what is changed on its cards.
class Changing extends StatefulWidget {
  const Changing({super.key, required this.said});
  final List<String> said;

  @override
  State<Changing> createState() => _ChangingState();
}

class _ChangingState extends State<Changing> {
  final _knobs = {'forecast': few, 'many': many};
  static const _places = {'forecast': Offset.zero, 'many': Offset(400, 0)};

  @override
  Widget build(BuildContext context) => Bed(
    flow: (cards: [for (final MapEntry(:key, :value) in _knobs.entries) cardWith(key, value)], wires: const [], places: _places), onFold: (_) {},
    turning: (
      onTurn: (step, name, value) {
        widget.said.add('$step.$name = $value');
        setState(() => _knobs[step] = [for (final one in _knobs[step]!) one.name == name ? withValue(one, value) : one]);
      },
      onMore: (step) => widget.said.add('more of $step'),
    ),
  );
}

extension on WidgetTester {
  Future<TestGesture> startOn(List<String> said, {String theme = 'dark'}) async {
    await show(this, Changing(said: said), theme: theme);
    await pump();
    await tap(find.text('100%'));
    await pump(const Duration(milliseconds: 200));
    final hand = await createGesture(kind: ui.PointerDeviceKind.mouse);
    await hand.addPointer(location: gripOf('forecast'));
    addTearDown(hand.removePointer);
    return hand;
  }

  /// The pointer goes to the head of a card, which brings its real fields.
  Future<void> goTo(TestGesture hand, String name) async {
    await hand.moveTo(gripOf(name) + const Offset(1, 0));
    await pump();
    await pump();
  }

  Finder line(String name) => find.ancestor(of: find.text(name), matching: find.byType(KnobLine));

  /// The value of this one, `right` from its edge.
  Offset valueOf(String name, {double right = 40}) => getRect(line(name)).centerRight - Offset(right, 0);

  Future<Uint8List> pixels(Rect box) async {
    final boundary = renderObject<RenderRepaintBoundary>(find.byType(RepaintBoundary).first);
    return (await runAsync(() async {
      final image = await boundary.toImage();
      final recorder = ui.PictureRecorder();
      ui.Canvas(recorder).drawImageRect(image, box, Offset.zero & box.size, Paint());
      final part = await recorder.endRecording().toImage(box.width.toInt(), box.height.toInt());
      return (await part.toByteData())!.buffer.asUint8List();
    }))!;
  }
}

void main() {
  for (final theme in ['dark', 'light']) {
    testWidgets('the real fields are exactly where the drawn ones were, $theme', (tester) async {
      final hand = await tester.startOn([], theme: theme);
      for (final name in ['forecast', 'many']) {
        await hand.moveTo(tester.corner + const Offset(5, 5));
        await tester.pump();
        expect(find.byType(KnobsOnTop), findsNothing);
        final box = tester.boxOf(name), drawn = await tester.pixels(box);
        await see(tester, 'fields-$name-$theme-drawn');
        await tester.goTo(hand, name);
        expect(find.byType(KnobsOnTop), findsOne);
        await see(tester, 'fields-$name-$theme');
        final real = await tester.pixels(box);
        var others = 0;
        for (var i = 0; i < real.length; i += 4) {
          if ((real[i] - drawn[i]).abs() > 40) others += 1;
        }
        // Only a text that is too long ends in another way, and letters are rounded to whole pixels.
        expect(others, lessThan(100), reason: '$others pixels of $name look different');
      }
    });
  }

  testWidgets('arrows, typing, a list and a box give other values', (tester) async {
    final said = <String>[], hand = await tester.startOn(said);
    await tester.goTo(hand, 'forecast');
    final more = tester.getRect(tester.line('days')).centerRight - const Offset(12, 0);
    for (var i = 0; i < 3; i++) {
      await tester.click(more);
      await tester.pump();
    }
    expect(said, ['forecast.days = 8', 'forecast.days = 9', 'forecast.days = 10']);
    said.clear();
    await tester.click(tester.valueOf('skip_holidays', right: 14));
    expect(said, ['forecast.skip_holidays = false']);
    said.clear();
    await tester.click(tester.valueOf('round_to'));
    await tester.pump();
    tester.testTextInput.enterText('0.25');
    await tester.pump();
    // Away from the card, and what is typed stays.
    await hand.moveTo(tester.corner + const Offset(6, 6));
    await tester.pump();
    expect(find.text('0.25', findRichText: true), findsWidgets);
    await tester.key(LogicalKeyboardKey.enter);
    expect(said, ['forecast.round_to = 0.25']);
    said.clear();
    await tester.goTo(hand, 'forecast');
    await tester.click(tester.valueOf('average'));
    await tester.pump(const Duration(milliseconds: 300));
    await tester.tap(find.text('median').last);
    expect(said, ['forecast.average = median']);
    await tester.pump(const Duration(seconds: 1));
  });

  testWidgets('a card with many shows ten, and says where all of them are', (tester) async {
    final said = <String>[], hand = await tester.startOn(said);
    await tester.goTo(hand, 'many');
    expect(find.byType(KnobLine), findsNWidgets(10));
    await tester.tap(find.text('3 more'));
    expect(said, ['more of many']);
    await tester.pump(const Duration(seconds: 1));
  });

  testWidgets('a card is still dragged by its values, and they go along', (tester) async {
    final hand = await tester.startOn([]);
    await tester.goTo(hand, 'forecast');
    final home = tester.placeOf('forecast'), at = tester.getRect(tester.line('days')).centerLeft + const Offset(15, 0);
    await hand.moveTo(at);
    await hand.down(at);
    await hand.moveTo(at + const Offset(0, 30));
    await hand.moveTo(at + const Offset(0, 80));
    await tester.pump();
    expect(find.byType(KnobsOnTop), findsNothing);
    await hand.up();
    await tester.pump();
    expect(tester.placeOf('forecast') - home, const Offset(0, 80));
    await tester.goTo(hand, 'forecast');
    expect(tester.getRect(tester.line('days')).top, closeTo(tester.boxOf('forecast').top + topOfKnobs(tester.scene.byName['forecast']!), 0.01));
  });

  testWidgets('keys in a field are not for the board, and far away the card has the keyboard', (tester) async {
    final hand = await tester.startOn([]);
    await tester.goTo(hand, 'forecast');
    final before = tester.seen;
    await tester.click(tester.valueOf('title'));
    await tester.pump();
    for (final key in [LogicalKeyboardKey.keyF, LogicalKeyboardKey.digit0, LogicalKeyboardKey.arrowLeft, LogicalKeyboardKey.equal, LogicalKeyboardKey.keyS, LogicalKeyboardKey.space]) {
      await tester.key(key);
    }
    expect([tester.seen, tester.focused], [before, isNot('forecast')]);
    tester.scene.zoomBy(0.4);
    await tester.pump(const Duration(milliseconds: 200));
    await tester.pump();
    await tester.pump();
    expect(tester.focused, 'forecast');
    expect(find.byType(KnobsOnTop), findsNothing);
  });
}
