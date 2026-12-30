// Tells the system how the app looks, so that the bar above the window goes with it.

import 'package:flutter/widgets.dart';

import 'system.dart';

class Outside extends StatefulWidget {
  const Outside({super.key, required this.isDark, required this.page, required this.child});
  final bool isDark;
  final Color page;
  final Widget child;

  @override
  State<Outside> createState() => _OutsideState();
}

class _OutsideState extends State<Outside> {
  void _tell() => system.setLook(isDark: widget.isDark, page: widget.page);

  @override
  void initState() {
    super.initState();
    _tell();
  }

  @override
  void didUpdateWidget(Outside old) {
    super.didUpdateWidget(old);
    if (old.isDark != widget.isDark || old.page != widget.page) _tell();
  }

  @override
  Widget build(BuildContext context) => widget.child;
}
