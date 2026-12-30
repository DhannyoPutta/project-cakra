// The parts that the gallery leaves out.

import 'package:cakrawala_app/look/wear.dart';
import 'package:cakrawala_app/parts/choice.dart';
import 'package:cakrawala_app/parts/menu.dart';
import 'package:cakrawala_app/parts/popup.dart';
import 'package:cakrawala_app/parts/swatches.dart';
import 'package:cakrawala_app/parts/toast.dart';
import 'package:cakrawala_app/parts/value.dart';
import 'package:cakrawala_app/state.dart';
import 'package:flutter/widgets.dart';
import 'package:flutter_test/flutter_test.dart';

import '../see.dart';

Knob knob(String name, String takes, String? value, String? usual, [List<String>? options]) =>
    Knob({'name': name, 'takes': takes, 'value': value, 'usual': usual, 'options': options, 'is_set': value != usual, 'can_go_back': true, 'is_extra': false});

final knobs = [
  knob('days', 'whole', '14', '7'), knob('rate', 'number', '0.25', '0.25'), knob('title', 'text', null, null), knob('is_calm', 'switch', 'true', 'true'),
  knob('is_open', 'switch', 'false', 'true'), knob('way', 'one_of', 'mean', 'mean', ['mean', 'median']),
  knob('a_very_long_name_of_it', 'text', 'and a long value that has no room', ''),
];

void main() {
  for (final theme in ['dark', 'light']) {
    testWidgets('values, a small window and a toast, $theme', (tester) async {
      debugDisableShadows = false;
      final opener = FocusNode(), toasts = Toasts();
      addTearDown(opener.dispose);
      toasts.sayOf([(text: 'Removed ', isName: false), (text: 'visits', isName: true), (text: '.', isName: false)], offer: (words: 'Undo', act: () {}));
      final canvases = [for (final MapEntry(:key, :value) in themes[theme]!.canvases.entries) (key, value.back)];
      Widget column(double width, Widget Function(Knob knob) draw) => SizedBox(width: width,
        child: Column(spacing: 4, children: [for (final one in knobs) draw(one)]));
      Widget page(String colour) => Builder(builder: (context) => ColoredBox(color: Look.of(context).colours.panel, child: Stack(children: [
        Padding(padding: const EdgeInsets.all(24), child: Row(crossAxisAlignment: CrossAxisAlignment.start, spacing: 24, children: [
          column(230, (knob) => KnobLine(knob: knob, width: 110, turn: (_) {})), column(230, (knob) => KnobLine(knob: knob, width: 110)),
          column(130, (knob) => Value(knob: knob, width: 120, turn: (_) {})),
        ])),
        Positioned.fill(child: Toast(toasts)),
        Popup(title: 'Theme', at: const Offset(694, 32), opener: opener, onClose: () {}, children: [
          Lines(words: 'Theme', all: const [('dark', 'Dark'), ('light', 'Light'), ('computer', 'Same as this computer')], value: 'dark', onPick: (_) {}),
          const PopupRule(), const PopupTitle('Background of the canvas'),
          Swatches(words: 'Background of the canvas', all: canvases, value: colour, onPick: (_) {}),
          Item('A line with more', more: '108', onPress: () {}), Item('cafe', below: '/home/somebody/projects/cafe', onPress: () {}),
          Item('Remove this filter', isApart: true, onPress: () {}),
        ]),
      ])));
      await show(tester, page(canvases.first.$1), size: const Size(1116, 916), theme: theme);
      await tester.pump();
      await see(tester, 'more-$theme');
      expect(tester.takeException(), null);

      await show(tester, page('#3a6ea5'), size: const Size(1116, 916), theme: theme);
      await tester.tap(find.bySemanticsLabel('Own colour'));
      await tester.pump();
      await tester.pump();
      expect(find.byType(ColourPicker), findsOneWidget);
      await see(tester, 'colour-$theme');
      expect(tester.takeException(), null);
      debugDisableShadows = true;
      await tester.pumpWidget(const SizedBox());
      toasts.dispose();
    });
  }
}
