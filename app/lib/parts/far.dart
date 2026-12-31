// Whether the canvas is far away. Only what looks different from there listens to it, so that a
// board with many charts does not build all of them again when a zoom ends.

import 'package:flutter/widgets.dart';

/// Around the cards of the canvas. Anywhere else, nothing is far away.
class Far extends InheritedWidget {
  const Far({super.key, required this.isFar, required super.child});
  final bool isFar;

  /// Whether it is so far away that nobody can read small words.
  static bool of(BuildContext context) => context.dependOnInheritedWidgetOfExactType<Far>()?.isFar ?? false;

  @override
  bool updateShouldNotify(Far old) => old.isFar != isFar;
}

/// What nobody can read from far away. It keeps its room, so that nothing moves when the canvas comes closer.
class Near extends StatelessWidget {
  const Near({super.key, required this.child});
  final Widget child;

  @override
  Widget build(BuildContext context) => Visibility(visible: !Far.of(context), maintainSize: true, maintainState: true, maintainAnimation: true, child: child);
}
