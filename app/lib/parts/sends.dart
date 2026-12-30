// Fields that belong to one question. Enter in any of them answers it, as the button below does.

import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';

bool _isEnter(KeyEvent event) => event.logicalKey == LogicalKeyboardKey.enter || event.logicalKey == LogicalKeyboardKey.numpadEnter;

class Sends extends StatelessWidget {
  const Sends({super.key, required this.onSend, required this.child, this.label, this.onEscape});
  final VoidCallback onSend;
  final VoidCallback? onEscape;

  /// For screen readers, what the question is.
  final String? label;
  final Widget child;

  @override
  Widget build(BuildContext context) => Semantics(
    container: label != null, explicitChildNodes: label != null, label: label,
    child: FocusTraversalGroup(child: Focus(
      canRequestFocus: false, skipTraversal: true,
      onKeyEvent: (_, event) {
        final act = _isEnter(event) ? onSend : event.logicalKey == LogicalKeyboardKey.escape ? onEscape : null;
        if (act == null || event is! KeyDownEvent) return KeyEventResult.ignored;
        act();
        return KeyEventResult.handled;
      },
      child: child,
    )),
  );
}

/// Around a field for several lines. Enter begins the next one there.
class KeepsEnter extends StatelessWidget {
  const KeepsEnter({super.key, required this.child});
  final Widget child;

  @override
  Widget build(BuildContext context) => Focus(
    canRequestFocus: false, skipTraversal: true, onKeyEvent: (_, event) => _isEnter(event) ? KeyEventResult.skipRemainingHandlers : KeyEventResult.ignored, child: child,
  );
}
