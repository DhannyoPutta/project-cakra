import 'package:flutter/widgets.dart';

/// Around a card. It says whether a picture of it is made just now.
class Taking extends InheritedNotifier<ValueNotifier<bool>> {
  const Taking({super.key, required ValueNotifier<bool> isTaken, required super.child}) : super(notifier: isTaken);

  static bool _isOn(BuildContext context) => context.dependOnInheritedWidgetOfExactType<Taking>()?.notifier?.value ?? false;
}

/// What is only there while somebody does something. It is left out when a card is saved.
class Passing extends StatelessWidget {
  const Passing({super.key, required this.child});
  final Widget child;

  @override
  Widget build(BuildContext context) => Visibility.maintain(visible: !Taking._isOn(context), child: child);
}
