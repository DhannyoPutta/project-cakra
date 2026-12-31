// Which theme shows and what is behind the cards. Whatever somebody chooses, all can be read.

import 'package:cakrawala_app/look/mixing.dart';
import 'package:cakrawala_app/look/wear.dart';
import 'package:flutter/painting.dart';
import 'package:flutter_test/flutter_test.dart';

(String, String, String) kept(Looks looks) => (looks.theme, looks.canvas['dark']!, looks.canvas['light']!);

void main() {
  test('what is missing or not known is as at first', () {
    const first = ('dark', 'Charcoal', 'Silver');
    expect(kept(readLooks({})), first);
    expect(kept(readLooks({'theme': 'pink', 'dark': 'Silver', 'light': '#12'})), first);
    expect(kept(readLooks({'theme': 'constructor', 'dark': 'constructor', 'light': 'toString'})), first);
    expect(kept(readLooks({'theme': 'computer', 'dark': 'Navy', 'light': '#A0b1c2'})), ('computer', 'Navy', '#A0b1c2'));
  });

  test('words can be read in every theme on all that they stand on', () {
    for (final MapEntry(key: side, value: theme) in themes.entries) {
      final c = theme.colours;
      final words = {'text': c.text, 'soft': c.soft, 'light': c.light, 'medium': c.medium, 'heavy': c.heavy, 'note': c.note, 'wrong': c.wrong};
      final unders = {'page': c.page, 'panel': c.panel, 'card': c.card, 'well': c.well, 'tip': c.tip};
      void reads(String said, Color word, Color under, [double least = 4.5]) =>
          expect(contrast(word, under), greaterThanOrEqualTo(least), reason: '$side: $said');
      for (final word in words.entries) {
        for (final under in unders.entries) {
          reads('${word.key} on ${under.key}', word.value, under.value);
        }
      }
      reads('extreme on panel', c.extreme, c.panel);
      reads('extreme on card', c.extreme, c.card);
      for (final word in ['text', 'soft', 'medium', 'note', 'wrong']) {
        reads('$word on tabHover', words[word]!, c.tabHover);
      }
      reads('onMain on main', c.onMain, c.main);
      reads('onOff on off', c.onOff, c.off, 3);
      reads('codeWord on panel', c.codeWord, c.panel);
      reads('codeText on panel', c.codeText, c.panel);
      reads('codeNumber on panel', c.codeNumber, c.panel);
      reads('hint on well', c.hint, c.well);
      reads('lineNumber on panel', c.lineNumber, c.panel);
      reads('text on tag', c.text, c.tag);
      reads('text on story', c.text, c.story);
      reads('soft on story', c.soft, c.story);
      reads('the terminal', theme.terminal.foreground, theme.terminal.background);
    }
  });

  test('the wires and the words on the canvas can be seen on every colour behind them', () {
    const steps = [0, 51, 102, 119, 128, 153, 204, 255];
    final own = [for (final r in steps) for (final g in steps) for (final b in steps) writeColour(Color.fromARGB(255, r, g, b))];
    for (final side in themes.keys) {
      for (final name in [...themes[side]!.canvases.keys, ...own]) {
        final on = OnCanvas.of(side, name), said = '$side on $name';
        expect(contrast(on.wire, on.back), greaterThanOrEqualTo(2.99), reason: '$said: wire');
        expect(contrast(on.main, on.back), greaterThanOrEqualTo(3), reason: '$said: main');
        for (final MapEntry(:key, :value) in on.wires.entries) {
          expect(contrast(value, on.back), greaterThanOrEqualTo(3), reason: '$said: a $key wire');
        }
        for (final word in [on.soft, on.text, on.note]) {
          expect(contrast(word, on.back), greaterThanOrEqualTo(4.5), reason: said);
        }
        expect(on.gridFine != on.back && on.gridStrong != on.gridFine, true, reason: said);
      }
    }
  });

  test('the colours of wires can be told apart on a card, and are none that means something', () {
    for (final theme in themes.values) {
      final colours = theme.colours;
      expect(colours.wires.keys, ['blue', 'teal', 'purple', 'pink', 'orange']);
      expect(colours.wires.values.toSet(), hasLength(5));
      for (final MapEntry(:key, :value) in colours.wires.entries) {
        expect(contrast(value, colours.card), greaterThanOrEqualTo(3), reason: key);
        expect([colours.light, colours.note, colours.extreme], isNot(contains(value)), reason: key);
        expect(colours['wire${key[0].toUpperCase()}${key.substring(1)}'], value);
      }
    }
  });

  test('the lines on an own colour go away from it, to where there is more room', () {
    double bright(Color colour) => colour.r + colour.g + colour.b;
    final low = readColour('#101820'), high = readColour('#f0e8d8');
    expect(bright(canvasOn(low).wire), greaterThan(bright(low)));
    expect(bright(canvasOn(high).wire), lessThan(bright(high)));
  });
}
