// The search above the stage of a lens with letters, and the buttons for closer and further away.

import 'dart:async';

import 'package:flutter/widgets.dart';

import '../../core/door.dart';
import '../../look/theme.dart';
import '../../look/wear.dart';
import '../../parts/button.dart';
import '../../parts/field.dart';
import '../../state.dart' show large;
import '../lens.dart';
import '../span.dart';

mixin Searching on Lens {
  String find = '';

  /// What came of it, in words.
  String? said;
  bool _isSearching = false;

  void say(String? words) {
    said = words;
    tell();
  }

  /// Goes to what was typed, and gives what was found in words. Nothing if there is no such thing.
  Future<String?> searchFor(String typed, {required bool isBack});

  /// Somebody emptied the field.
  void forget() {}

  Future<void> search({bool isBack = false}) async {
    final typed = find.trim();
    if (typed.isEmpty || _isSearching) return;
    _isSearching = true;
    say('Looking…');
    try {
      say(await searchFor(typed, isBack: isBack) ?? 'Nothing found');
    } on Object catch (error) {
      if (!isGone) say(large(wordsOf(error)));
    } finally {
      _isSearching = false;
    }
  }

  static const tooMuch = 'That would read too much at once';

  List<Widget> searchTools(BuildContext context, {required String words, required String hint}) {
    final look = Look.of(context);
    return [
      if (said?.isNotEmpty ?? false) Semantics(liveRegion: true, child: Text(
        said!, style: look.words(size: Fonts.small, line: Fonts.lineSmall, colour: look.colours.soft),
      )),
      TextField(
        words: words, hint: hint, value: find, isSearch: true, isLow: true, width: 180,
        onType: (typed) {
          find = typed;
          said = null;
          if (typed.isEmpty) forget();
          tell();
        }, onEnter: () => unawaited(search()),
      ),
    ];
  }

  Widget zoomTools(Span span) => ListenableBuilder(listenable: span, builder: (_, _) => Row(mainAxisSize: MainAxisSize.min, children: [
    SignButton(words: 'Further away (-)', sign: 'm3 8h10', isLow: true, isOff: span.isAll, onPress: () => span.zoom(1 / 2)),
    SignButton(words: 'Closer (+)', sign: Signs.add, isLow: true, isOff: span.long <= span.least, onPress: () => span.zoom(2)),
  ]));

  /// The keys that all lenses with letters have.
  static bool onZoomKey(KeyEvent event, Span span) {
    switch (event.character) {
      case '+' || '=': span.zoom(1.5);
      case '-': span.zoom(1 / 1.5);
      case '0': span.showAll();
      default: return false;
    }
    return true;
  }
}
