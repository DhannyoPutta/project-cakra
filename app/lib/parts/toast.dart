// A sentence at the bottom of the window that goes away after a moment. One that offers something,
// such as a way back, has a button and a cross, and waits while somebody is on it.

import 'dart:async';

import 'package:flutter/widgets.dart';

import '../look/theme.dart';
import '../named.dart';
import 'above.dart';
import 'button.dart';
import 'marking.dart';

/// So long it stays.
const _read = Duration(seconds: 6), _offered = Duration(seconds: 8);

/// A piece of a sentence. A name can be any text of a project, so it is never looked through for
/// other names.
typedef Word = ({String text, bool isName});

/// What can be done about it.
typedef Offer = ({String words, VoidCallback act});

/// What is said now. Whoever has one gives it to everybody who says something there.
class Toasts extends ChangeNotifier {
  List<Word>? _words;
  String? _text;
  Offer? _offer;
  Timer? _timer;

  bool get isEmpty => _words == null && _text == null;
  Offer? get offer => _offer;

  /// The whole sentence that is there.
  String get said => _text ?? [for (final word in _words ?? const <Word>[]) word.text].join();

  /// Names in `these` show as names. Without a text, what is there goes away.
  void say(String? text, {Offer? offer}) => _set(text, null, offer);

  /// A sentence with names out of a project.
  void sayOf(List<Word> words, {Offer? offer}) => _set(null, words, offer);

  void close() => _set(null, null, null);

  /// While somebody is on it, it stays.
  void hold(bool isHeld) {
    _timer?.cancel();
    if (!isHeld && !isEmpty) _timer = Timer(_offer == null ? _read : _offered, close);
  }

  void _set(String? text, List<Word>? words, Offer? offer) {
    _text = text;
    _words = words;
    _offer = offer;
    // The same sentence once more is a new one.
    hold(false);
    notifyListeners();
  }

  @override
  void dispose() {
    _timer?.cancel();
    super.dispose();
  }
}

/// Stands at the bottom of what it is in, in the middle: `Positioned.fill(child: Toast(toasts))`.
class Toast extends StatelessWidget {
  const Toast(this.toasts, {super.key, this.above});
  final Toasts toasts;

  /// Shows over the others, and does not take their place.
  final Toasts? above;

  @override
  Widget build(BuildContext context) => Padding(
    padding: const EdgeInsets.fromLTRB(Gaps.l, 0, Gaps.l, Gaps.xxl),
    child: Align(alignment: Alignment.bottomCenter, child: Column(mainAxisSize: MainAxisSize.min, children: [
      if (above case final above?) _one(above, isAbove: true),
      _one(toasts),
    ])),
  );

  Widget _one(Toasts toasts, {bool isAbove = false}) => Semantics(container: true, liveRegion: true, child: ListenableBuilder(
    listenable: toasts,
    builder: (context, _) => toasts.isEmpty ? const SizedBox() : Padding(
      padding: EdgeInsets.only(bottom: isAbove && !(this.toasts.isEmpty) ? Gaps.s : 0),
      child: Over(child: Raised(round: Shapes.roundButton, child: Padding(
        padding: const EdgeInsets.symmetric(horizontal: Gaps.m, vertical: Gaps.s), child: toasts.offer == null ? Marking(child: _Said(toasts)) : _Offered(toasts),
      ))),
    ),
  ));
}

class _Said extends StatelessWidget {
  const _Said(this.toasts);
  final Toasts toasts;

  @override
  Widget build(BuildContext context) {
    final words = toasts._words;
    if (words == null) return Named(toasts._text ?? '');
    return Text.rich(TextSpan(children: [
      for (final word in words) TextSpan(text: word.text, style: word.isName ? const TextStyle(fontWeight: Fonts.strong) : null),
    ]));
  }
}

class _Offered extends StatefulWidget {
  const _Offered(this.toasts);
  final Toasts toasts;

  @override
  State<_Offered> createState() => _OfferedState();
}

class _OfferedState extends State<_Offered> {
  final _focus = FocusNode(canRequestFocus: false, skipTraversal: true), _marked = MarkingFocus(skipTraversal: true);

  /// Where the keyboard was before it came here.
  FocusNode? _before;
  bool _isOver = false;

  @override
  void initState() {
    super.initState();
    FocusManager.instance.addListener(_onFocus);
    _onFocus();
  }

  @override
  void dispose() {
    FocusManager.instance.removeListener(_onFocus);
    _focus.dispose();
    _marked.dispose();
    super.dispose();
  }

  void _onFocus() {
    if (!_focus.hasFocus) _before = FocusManager.instance.primaryFocus;
  }

  void _hold({bool? isOver}) {
    _isOver = isOver ?? _isOver;
    // Who only marked its words has not come to stay.
    widget.toasts.hold(_isOver || _focus.hasFocus && !_marked.hasFocus);
  }

  void _leave() {
    if (_focus.hasFocus && (_before?.context?.mounted ?? false)) _before!.requestFocus();
    widget.toasts.close();
  }

  @override
  Widget build(BuildContext context) => MouseRegion(
    onEnter: (_) => _hold(isOver: true), onExit: (_) => _hold(isOver: false),
    child: Focus(focusNode: _focus, onFocusChange: (_) => _hold(), child: Row(mainAxisSize: MainAxisSize.min, spacing: Gaps.m, children: [
      // A title can be long. The buttons stay in sight.
      Flexible(child: Marking(focus: _marked, child: _Said(widget.toasts))),
      Button(widget.toasts.offer!.words, onPress: () {
        final act = widget.toasts.offer!.act;
        _leave();
        act();
      }),
      SignButton(words: 'Close', sign: Signs.close, onPress: _leave),
    ])),
  );
}
