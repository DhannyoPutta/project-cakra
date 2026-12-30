import 'package:flutter/widgets.dart';

/// What is only there while somebody does something. It is left out when a card is saved as a drawing.
class Passing extends StatelessWidget {
  const Passing({super.key, required this.child});
  final Widget child;

  @override
  Widget build(BuildContext context) => child;
}
