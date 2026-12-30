// The ground that something stands on: a part of the screen with its own colour and round corners.

import 'package:flutter/widgets.dart';

import '../look/theme.dart';
import '../look/wear.dart';

class Panel extends StatelessWidget {
  const Panel({super.key, required this.child, this.padding = const EdgeInsets.symmetric(horizontal: Gaps.l, vertical: Gaps.m), this.isUnderTab = false});
  final Widget child;
  final EdgeInsets padding;

  /// The first tab of a row stands on its corner.
  final bool isUnderTab;

  @override
  Widget build(BuildContext context) {
    const round = Radius.circular(Shapes.roundPanel);
    return Container(
      padding: padding,
      decoration: BoxDecoration(
        color: Look.of(context).colours.panel, borderRadius: BorderRadius.only(topLeft: isUnderTab ? Radius.zero : round, topRight: round, bottomLeft: round, bottomRight: round),
      ),
      child: child,
    );
  }
}
