// Every part with its states, in the order of the drawing that was agreed on. It is for tests, and
// for looking at them all at once. It is not part of the app.

import 'package:cakrawala_app/look/theme.dart';
import 'package:cakrawala_app/look/wear.dart';
import 'package:cakrawala_app/parts/button.dart';
import 'package:cakrawala_app/parts/calendar.dart';
import 'package:cakrawala_app/parts/choice.dart';
import 'package:cakrawala_app/parts/days.dart';
import 'package:cakrawala_app/parts/field.dart';
import 'package:cakrawala_app/parts/list.dart';
import 'package:cakrawala_app/parts/menu.dart';
import 'package:cakrawala_app/parts/message.dart';
import 'package:cakrawala_app/parts/press.dart';
import 'package:cakrawala_app/parts/question.dart';
import 'package:cakrawala_app/parts/section.dart';
import 'package:cakrawala_app/parts/slider.dart';
import 'package:cakrawala_app/parts/tabs.dart';
import 'package:cakrawala_app/parts/tag.dart';
import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';

class Gallery extends StatefulWidget {
  const Gallery({super.key});

  @override
  State<Gallery> createState() => GalleryState();
}

class GalleryState extends State<Gallery> {
  /// What was pressed.
  final pressed = <String>[];
  String text = '', city = 'Milan', hue = 'orange', period = 'week';
  num days = 14, share = 62;
  bool isTicked = false, isOn = true, isMenu = false, isAsking = false;
  Span span = (from: '2027-01-12', to: '2027-01-16');
  Ends age = (from: 20, to: 60);
  int tab = 0;
  final more = FocusNode();

  @override
  void dispose() {
    more.dispose();
    super.dispose();
  }

  VoidCallback press(String name) => () => pressed.add(name);
  void set(VoidCallback change) => setState(change);

  static const cities = [Choice('Milan'), Choice('Oslo'), Choice('Osaka'), Choice('Rome')];
  static const periods = [('day', 'Day'), ('week', 'Week'), ('month', 'Month')];

  Widget part(String title, List<Widget> children) => Padding(padding: const EdgeInsets.only(bottom: 24), child: Column(
    crossAxisAlignment: CrossAxisAlignment.stretch,
    children: [
      Padding(padding: const EdgeInsets.only(bottom: 12), child: Text(title,
        style: Look.of(context).words(size: Fonts.title, line: 20, weight: FontWeight.w700))),
      ...children,
    ],
  ));

  Widget line(List<Widget> children) => Padding(padding: const EdgeInsets.only(bottom: 16), child: Wrap(spacing: 24, runSpacing: 16, children: children));

  Widget escaping(Widget child) => Focus(
    canRequestFocus: false, skipTraversal: true, child: child,
    onKeyEvent: (_, event) {
      if (event is KeyDownEvent && event.logicalKey == LogicalKeyboardKey.escape) press('escape')();
      return KeyEventResult.ignored;
    },
  );

  Widget says(String words) => Text(words, style: TextStyle(color: Look.of(context).colours.soft));

  @override
  Widget build(BuildContext context) {
    final look = Look.of(context), colours = look.colours;
    void nothing(Object? _) => press('off')();
    return Container(color: colours.panel, padding: const EdgeInsets.all(24),
      child: DefaultTextStyle(style: look.words(size: Fonts.calm, line: Fonts.line), child: Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        part('Buttons', [
          line([Button('Run all', kind: 'main', onPress: press('main')), Button('Run all', kind: 'main', isOff: true, onPress: press('off'))]),
          line([
            Button('Cancel', onPress: press('plain')), Button('Cancel', isOff: true, onPress: press('off')),
            Button('Running', isWorking: true, onPress: press('off')),
            const Button('Step', sign: Signs.add, onPress: null),
          ]),
          line([Button('Show all', kind: 'text', onPress: press('text')), Button('Show all', kind: 'text', isOff: true, onPress: press('off'))]),
          line([
            SignButton(words: 'Filter', sign: Signs.filter, onPress: press('sign')),
            SignButton(words: 'Filter, off', sign: Signs.filter, isOff: true, onPress: press('off')),
            const Button('Run it', isLow: true, onPress: null), SignButton(words: 'Keep', sign: Signs.star, isLow: true, isOn: true, onPress: press('low')),
            const Button('Snap: on', isLow: true, isOn: true, onPress: null), Press(onPress: () {}, builder: (_, _) => const Text('Anything')),
          ]),
        ]),
        part('Fields', [
          line([
            TextField(words: 'Name', hint: 'Name of the step', value: text, onType: (now) => set(() => text = now)),
            TextField(words: 'Off', value: 'visits', isOff: true, onType: nothing),
            TextField(words: 'Limit', isNamed: true, value: 'ten', unit: 'minutes', wrong: 'This must be a number.', onType: (_) => press('limit')()),
            NumberField(words: 'Days', isNamed: true, value: days, from: 1, to: 20, onType: (now) => set(() => days = now)),
            TextField(words: 'Search', hint: 'Search', isSearch: true, value: '', onType: (_) => press('search')()),
            TextField(words: 'As wide as it is long', isCode: true, letters: 9, value: 'days = 14', onType: (_) => press('fitted')()),
            LongField(words: 'Why', value: 'Rain keeps people away, but not on Saturdays.', onType: (_) => press('why')()),
          ]),
          says('{"text":"$text","days":$days}'),
        ]),
        part('Choosing', [
          line([
            OneOf(words: 'Period', all: periods, value: period, onPick: (now) => set(() => period = now)),
            OneOf(words: 'Low period', isLow: true, all: periods, value: period, onPick: (now) => set(() => period = now)),
            Tick('Show the range', isOn: isTicked, onTurn: (now) => set(() => isTicked = now)),
            Tick('All', isOn: false, isSome: true, onTurn: (_) => press('some')()),
            Tick('Off', isOn: true, isOff: true, onTurn: nothing),
            Switch('Ask before heavy steps', isOn: isOn, onTurn: (now) => set(() => isOn = now)),
          ]),
          escaping(line([
            PickList(words: 'City', value: city, all: cities, onPick: (now) => set(() => city = now)),
            PickList(words: 'Colour', value: hue, onPick: (now) => set(() => hue = now), all: [
              Choice('blue', words: 'Blue', colour: colours.seriesBlue), Choice('orange', words: 'Orange', colour: colours.seriesOrange),
              Choice('teal', words: 'Teal', colour: colours.seriesTeal),
            ]),
            PickList(words: 'Off list', value: 'Milan', all: cities, isOff: true, onPick: nothing),
            PickList(words: 'Many', isCode: true, isLow: true, value: 'column_7', all: [for (var i = 1; i <= 60; i++) Choice('column_$i')],
              onPick: (_) => press('many')()),
          ])),
          line([
            PickList(
              words: 'Add an input', kind: 'text', value: '', hint: '+ add', all: const [...cities, Choice('', words: 'Nothing else', isOff: true)],
              onPick: (_) => press('added')(),
            ),
            Days(from: span.from, to: span.to, near: '2027-01-01', onPick: (now) => set(() => span = now)),
          ]),
          says('{"city":"$city","hue":"$hue","period":"$period","isTicked":$isTicked,"isOn":$isOn,"from":"${span.from}","to":"${span.to}"}'),
        ]),
        part('Sliders', [
          line([
            Slider(words: 'Share', value: share, from: 0, to: 100, say: (value) => '$value%', onSlide: (now) => set(() => share = now)),
            Range(words: 'Age', value: age, from: 0, to: 100, onSlide: (now) => set(() => age = now)),
            Slider(words: 'Off slider', value: 30, from: 0, to: 100, isOff: true, onSlide: nothing),
          ]),
          says('{"share":$share,"from":${age.from},"to":${age.to}}'),
        ]),
        // In an area that cuts off what is larger, as a card at the right edge of a panel.
        part('Menu', [escaping(Align(alignment: Alignment.centerLeft, child: Container(
          key: const Key('area'), width: 400, height: 180, alignment: Alignment.topRight, decoration: BoxDecoration(border: Border.all(color: colours.edge)),
          child: ClipRect(child: Stack(alignment: Alignment.topRight, children: [
            const SizedBox.expand(),
            Menu(
              words: 'More about it', opener: more, isOpen: isMenu, onClose: () => set(() => isMenu = false),
              items: [
                Act('Change', onPick: press('change')), Act('Copy', onPick: press('copy')), Act('Paste', onPick: press('off'), isOff: true),
                Act('Delete', onPick: press('delete'), isApart: true),
              ],
              child: SignButton(words: 'More', sign: Signs.more, isLow: true, focus: more, isOpen: isMenu, onPress: () => set(() => isMenu = !isMenu)),
            ),
          ])),
        )))]),
        part('Names, tabs and labels', [
          line([const Tag('O(n)'), Chip('city is Milan', remove: 'Remove the filter of city', onRemove: press('chip'))]),
          Bar(children: [
            const Name('visits'),
            Tabs(at: tab, count: 3, onGo: (now) => set(() => tab = now), children: [
              for (final (i, name) in const ['Result', 'Setup', 'Views'].indexed) Tab(name, isOn: i == tab, isApart: i == 2, onPress: () => set(() => tab = i)),
            ]),
            const Name('visits', isQuiet: true),
          ]),
        ]),
        part('Messages', [
          for (final one in [
            Message(kind: 'news', acts: [Button('Run it', isLow: true, onPress: press('run it'))],
              child: const Bolder(['The result of ', 'visits', ' is out of date.'])),
            const Message(kind: 'note', isSaid: true, acts: [Button('Compare', isLow: true, onPress: null)], child: Text('Another program changed this file.')),
            const Message(kind: 'wrong', isSaid: true, child: Bolder(['Line 4: there is no column called ', 'citty', '.'])),
          ]) Padding(padding: const EdgeInsets.only(bottom: 16), child: one),
          line(const [
            Empty(act: Button('Run it', onPress: null), children: [Text('This step has not run yet.')]),
            Empty(part: 0.62, children: [Text('Reading 84 million rows')]),
            Empty(isFailed: true, act: Button('Show why', onPress: null), children: [Text('The step failed.')]),
          ]),
          const Box(title: 'Setup', children: [NamedRow(words: 'Days', children: [Button('14', onPress: null)])]),
        ]),
        part('Question', [Align(alignment: Alignment.centerLeft, child: SizedBox(width: 330, child: Column(
          crossAxisAlignment: CrossAxisAlignment.start, spacing: 16,
          children: [
            Button('Read all', onPress: () => set(() => isAsking = true)),
            if (isAsking) Question(
              about: 'Before it is read', title: 'Read the whole table?', onLeave: () => set(() => isAsking = false),
              acts: [Button('Read it', kind: 'main', onPress: press('yes')), Button('Cancel', onPress: () => set(() => isAsking = false))],
              children: const [Text('It has 84 million rows. That is heavy work.')],
            ),
          ],
        )))]),
      ],
    )));
  }
}

/// Every second piece is bold.
class Bolder extends StatelessWidget {
  const Bolder(this.pieces, {super.key});
  final List<String> pieces;

  @override
  Widget build(BuildContext context) => Text.rich(TextSpan(children: [
    for (final (i, piece) in pieces.indexed) TextSpan(text: piece, style: i.isOdd ? const TextStyle(fontWeight: FontWeight.w700) : null),
  ]));
}
