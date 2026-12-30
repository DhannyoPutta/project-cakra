// Keeps the line at the top where it is while something above it gets another height, such as a chart
// that comes later. A browser does this by itself.

import 'package:flutter/rendering.dart';
import 'package:flutter/scheduler.dart';
import 'package:flutter/widgets.dart';

/// The letter at the top of what shows, in this text, and how far below the edge it begins.
typedef AtTop = ({String text, int letter, double away});

class Staying {
  Staying(this._at, {required this.render, required this.text, required this.above});
  AtTop? _at;
  final RenderEditable Function() render;
  final String Function() text;

  /// The room above the text, which scrolls with it.
  final double above;

  ScrollPosition? _heard;
  bool _isMoving = false;

  AtTop? get at => _at;

  /// After each frame in which something got another size.
  void stay(ScrollPosition scrolled) {
    if (scrolled != _heard) {
      _heard?.removeListener(_onScroll);
      (_heard = scrolled).addListener(_onScroll);
    }
    final at = _at;
    if (at == null || at.text != text()) return _look();
    final should = (_topOf(at.letter) - at.away + above).clamp(scrolled.minScrollExtent, scrolled.maxScrollExtent);
    if ((should - scrolled.pixels).abs() < 0.5) return;
    _isMoving = true;
    scrolled.jumpTo(should);
    _isMoving = false;
  }

  void dispose() => _heard?.removeListener(_onScroll);

  double _topOf(int letter) => render().getLocalRectForCaret(TextPosition(offset: letter)).top;

  /// The layout moves it too, if there is less than before. That is not where somebody wants to be.
  void _onScroll() {
    if (!_isMoving && SchedulerBinding.instance.schedulerPhase != SchedulerPhase.persistentCallbacks) _look();
  }

  void _look() {
    final top = _heard!.pixels - above;
    if (top <= 0) return _at = null;
    final own = render(), letter = own.getPositionForPoint(own.localToGlobal(Offset(0, top))).offset;
    _at = (text: text(), letter: letter, away: _topOf(letter) - top);
  }
}
