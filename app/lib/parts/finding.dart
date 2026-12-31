// Looks for words in an area, with Ctrl and F. A small field at the top goes through all places of
// everything in the area that is `Searched`: code, what a program printed, a story, the terminal.

import 'dart:async';
import 'dart:math';

import 'package:flutter/foundation.dart';
import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';

import '../look/colours.dart';
import '../look/theme.dart';
import '../look/wear.dart';
import 'above.dart';
import 'button.dart';
import 'typing.dart';

/// Nobody goes through more places than that, and each of them has to be drawn.
const mostPlaces = 10000;

typedef Place = ({int from, int to});

/// Where the words stand in the text, large or small letters alike.
List<Place> placesOf(String text, String words) => words.isEmpty ? const [] : [
  for (final found in RegExp(RegExp.escape(words), caseSensitive: false, unicode: true).allMatches(text).take(mostPlaces)) (from: found.start, to: found.end),
];

/// The ground of a place, below its letters. The one that somebody looks at has an edge too, so that not
/// only its colour tells it from the others.
void paintPlace(Canvas canvas, Rect place, Colours colours, {required bool isNow}) {
  final box = RRect.fromRectAndRadius(place, const Radius.circular(Shapes.roundWell));
  canvas.drawRRect(box, Paint()..color = colours.note.withValues(alpha: isNow ? 0.33 : 0.22));
  if (isNow) canvas.drawRRect(box, Paint()..color = colours.note..style = PaintingStyle.stroke..strokeWidth = Shapes.lineChosen);
}

/// The state of something with words. It says `Finding.changed` when they are others, or when it comes or goes.
abstract interface class Searched {
  /// Shows all places with these words, and says how many there are. Without words, none.
  int findAll(String words);

  /// Shows which place somebody looks at, and scrolls to it. Without one, only that they left.
  void lookAt(int? place);

  /// The first place from where somebody is in it. It can be behind the last one.
  int get next;

  /// A few words that are chosen in it, for which somebody could look.
  String? get chosen;

  /// Gives it the keyboard, at the place that was looked at last.
  void goThere();
}

/// Around what belongs together, such as a tab with all that is in it.
class Finding extends StatefulWidget {
  const Finding({super.key, this.isOver = false, required this.child});

  /// The field lies on what is there. Else it has a line of its own, and all below goes down.
  final bool isOver;
  final Widget child;

  static FindingState? maybeOf(BuildContext context) => context.findAncestorStateOfType<FindingState>();

  /// For keys that nobody took: opens the field where somebody was last. Gives whether there is such a place.
  static bool onKey(KeyEvent event) {
    if (!_isAsked(event)) return false;
    for (final one in FindingState._all) {
      if (one.isShown && one.open()) return true;
    }
    return false;
  }

  /// With Shift too, because programs in a terminal have a use for Ctrl and F alone.
  static bool _isAsked(KeyEvent event) {
    final keys = HardwareKeyboard.instance, isMac = defaultTargetPlatform == TargetPlatform.macOS;
    final hasOwn = isMac ? keys.isMetaPressed && !keys.isControlPressed : keys.isControlPressed && !keys.isMetaPressed;
    return event is KeyDownEvent && hasOwn && !keys.isAltPressed && event.logicalKey == LogicalKeyboardKey.keyF;
  }

  @override
  State<Finding> createState() => FindingState();
}

class FindingState extends State<Finding> {
  /// The one where somebody was last comes first.
  static final _all = <FindingState>[];

  final _inside = GlobalKey(), _field = GlobalKey<TypingState>(), _focus = FocusNode();
  bool _isOpen = false;
  String _words = '';
  List<({Searched it, int count})> _found = const [];

  /// Among all of them, counted from 0. Nothing if there is no place.
  int? _at;

  /// Where somebody was when they began to look.
  Searched? _from;

  int get _count => _found.fold<int>(0, (all, one) => all + one.count);

  /// A project behind another tab is still there.
  bool get isShown => mounted && !(context.findAncestorWidgetOfExactType<Offstage>()?.offstage ?? false);

  @override
  void initState() {
    super.initState();
    _all.add(this);
  }

  @override
  void dispose() {
    _all.remove(this);
    _focus.dispose();
    super.dispose();
  }

  void _come() => _all
    ..remove(this)
    ..insert(0, this);

  /// In the order in which they stand.
  List<Searched> _searched() {
    final all = <Searched>[];
    void look(Element one) {
      if (one is StatefulElement && one.state is Searched) return all.add(one.state as Searched);
      if (one.widget case Offstage(offstage: true)) return;
      one.visitChildElements(look);
    }

    _inside.currentContext?.visitChildElements(look);
    return all;
  }

  /// The one with the keyboard.
  static Searched? _held(List<Searched> all) {
    final at = FocusManager.instance.primaryFocus?.context;
    if (at == null || !at.mounted) return null;
    Searched? held = switch (at) { StatefulElement(state: final Searched it) => it, _ => null };
    at.visitAncestorElements((one) {
      if (one case StatefulElement(state: final Searched it)) held ??= it;
      return held == null;
    });
    return all.contains(held) ? held : null;
  }

  bool open() {
    final all = _searched();
    if (all.isEmpty) return false;
    if (_focus.hasFocus) {
      _field.currentState?.pickAll();
      return true;
    }
    final from = _from = _held(all), chosen = from?.chosen;
    setState(() => _isOpen = true);
    if (chosen != null && chosen.isNotEmpty && !chosen.contains('\n')) _words = chosen;
    _find(isNew: true);
    WidgetsBinding.instance.addPostFrameCallback((_) {
      if (!mounted) return;
      _focus.requestFocus();
      _field.currentState?.pickAll();
    });
    return true;
  }

  void _close() {
    final now = _now(), from = _from;
    setState(() {
      _isOpen = false;
      _at = null;
    });
    // What was looked at last gets the keyboard, or else what had it.
    final back = now?.it ?? from ?? _searched().firstOrNull;
    back?.goThere();
    for (final it in _searched()) {
      it.findAll('');
    }
    _found = const [];
  }

  ({Searched it, int place})? _now() {
    var left = _at;
    if (left == null) return null;
    for (final (:it, :count) in _found) {
      if (left! < count) return (it: it, place: left);
      left -= count;
    }
    return null;
  }

  void _find({required bool isNew}) {
    final all = _searched(), from = _from;
    _found = [for (final it in all) (it: it, count: it.findAll(_words))];
    final count = _count;
    int? at = count == 0 ? null : min<int>(_at ?? 0, count - 1);
    if (isNew && at != null) {
      final before = all.indexOf(from ?? all.first);
      final first = _found.take(max(0, before)).fold<int>(0, (sum, one) => sum + one.count);
      at = before < 0 ? 0 : (first + min<int>(all[before].next, _found[before].count)) % count;
    }
    setState(() => _at = at);
    _look(goes: isNew);
  }

  /// Without `goes`, what shows stays where it is.
  void _look({bool goes = true}) {
    final now = _now();
    for (final (:it, count: _) in _found) {
      if (it != now?.it) it.lookAt(null);
    }
    if (goes) now?.it.lookAt(now.place);
  }

  void _go(int by) {
    final count = _count;
    if (count == 0) return;
    setState(() => _at = ((_at ?? 0) + by) % count);
    _look();
  }

  bool _isWaiting = false;

  /// The words of something in it are others now. Whatever changes all the time asks for `later`.
  void changed({Duration later = Duration.zero}) {
    if (!_isOpen || _isWaiting) return;
    _isWaiting = true;
    void find() {
      _isWaiting = false;
      if (mounted && _isOpen) _find(isNew: false);
    }

    later > Duration.zero ? _later = Timer(later, find) : WidgetsBinding.instance.addPostFrameCallback((_) => find());
    WidgetsBinding.instance.ensureVisualUpdate();
  }

  Timer? _later;

  @override
  void deactivate() {
    if (_later?.isActive ?? false) {
      _later!.cancel();
      _isWaiting = false;
    }
    super.deactivate();
  }

  KeyEventResult _onKey(FocusNode _, KeyEvent event) {
    if (Finding._isAsked(event)) return open() ? KeyEventResult.handled : KeyEventResult.ignored;
    if (!_isOpen || event is! KeyDownEvent || event.logicalKey != LogicalKeyboardKey.escape) return KeyEventResult.ignored;
    _close();
    return KeyEventResult.handled;
  }

  KeyEventResult _onFieldKey(KeyEvent event) {
    if (event is KeyUpEvent) return KeyEventResult.ignored;
    final key = event.logicalKey;
    final by = switch (key) {
      LogicalKeyboardKey.enter || LogicalKeyboardKey.numpadEnter => HardwareKeyboard.instance.isShiftPressed ? -1 : 1,
      LogicalKeyboardKey.arrowDown => 1, LogicalKeyboardKey.arrowUp => -1, _ => 0,
    };
    if (by == 0) return KeyEventResult.ignored;
    _go(by);
    return KeyEventResult.handled;
  }

  String get _standing {
    final count = _count, at = _at;
    return _words.isEmpty ? '' : at == null ? 'None' : '${at + 1} of ${count >= mostPlaces ? '$mostPlaces+' : count}';
  }

  static const _wide = 294.0;

  Widget _bar(BuildContext context) {
    final look = Look.of(context), soft = look.colours.soft, isOff = _count == 0;
    return Semantics(container: true, explicitChildNodes: true, label: 'Search', child: Raised(round: Shapes.roundButton, child: Padding(
      padding: const EdgeInsets.fromLTRB(Gaps.s, Gaps.xs, Gaps.xs, Gaps.xs),
      child: Row(spacing: Gaps.xs, children: [
        Expanded(child: Typing(
          key: _field, words: 'Search for', value: _words, style: look.words(size: Fonts.calm, line: Fonts.line), hint: 'Search', focus: _focus, onKey: _onFieldKey,
          onType: (words) {
            _words = words;
            _find(isNew: true);
          },
        )),
        Semantics(liveRegion: true, child: Text(_standing, maxLines: 1, softWrap: false, style: look.words(size: Fonts.small, line: Fonts.line, colour: soft))),
        SignButton(words: 'The one before', sign: Signs.show, isLow: true, isOff: isOff, onPress: () => _go(-1)),
        SignButton(words: 'The next one', sign: Signs.hide, isLow: true, isOff: isOff, onPress: () => _go(1)),
        SignButton(words: 'Close the search', sign: Signs.close, isLow: true, onPress: _close),
      ]),
    )));
  }

  @override
  Widget build(BuildContext context) => Listener(
    onPointerDown: (_) => _come(),
    child: Focus(
      canRequestFocus: false, skipTraversal: true, onKeyEvent: _onKey, onFocusChange: (hasFocus) => hasFocus ? _come() : null,
      child: LayoutBuilder(builder: (context, room) {
        final wide = max(0.0, min(_wide, room.maxWidth - 2 * Gaps.s));
        return Stack(children: [
          Positioned.fill(top: _isOpen && !widget.isOver ? _high + Gaps.s : 0, child: KeyedSubtree(key: _inside, child: widget.child)),
          if (_isOpen) Positioned(top: Gaps.xs, right: Gaps.s, width: wide, height: _high, child: _bar(context)),
        ]);
      }),
    ),
  );

  static const _high = Heights.low + 2 * Gaps.xs + 2 * Shapes.line;
}
