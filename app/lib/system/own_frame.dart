// The window has no bar of the system above it. This tells the system where our own one is free, so that somebody
// can take the window there as in any other program. Only what is marked as free moves it. What nobody marked stays
// a button, a tab or a field.

import 'package:flutter/foundation.dart';
import 'package:flutter/rendering.dart';
import 'package:flutter/widgets.dart';

import '../parts/above.dart';
import 'larger.dart';
import 'system.dart';

/// A free place, or the button that makes the window fill the screen (`isFull`). Windows shows its ways to place the
/// window beside that one.
class Grip extends SingleChildRenderObjectWidget {
  const Grip({super.key, this.isFull = false, super.child});
  final bool isFull;

  @override
  RenderObject createRenderObject(BuildContext context) => _RenderGrip(isFull);

  @override
  void updateRenderObject(BuildContext context, RenderObject renderObject) => (renderObject as _RenderGrip).isFull = isFull;
}

class _RenderGrip extends RenderProxyBox {
  _RenderGrip(this.isFull);
  bool isFull;
  static final _all = <_RenderGrip>{};

  /// Without a child, it takes all the room that there is.
  @override
  Size computeSizeForNoChild(BoxConstraints constraints) => constraints.biggest;

  @override
  void attach(PipelineOwner owner) {
    super.attach(owner);
    _all.add(this);
  }

  @override
  void detach() {
    _all.remove(this);
    super.detach();
  }
}

/// Stands once around everything.
class OwnFrame extends StatefulWidget {
  const OwnFrame({super.key, required this.child});
  final Widget child;

  @override
  State<OwnFrame> createState() => _OwnFrameState();
}

class _OwnFrameState extends State<OwnFrame> {
  List<Rect>? _free;
  Rect? _full;
  double _larger = 1;

  @override
  void initState() {
    super.initState();
    WidgetsBinding.instance.addPostFrameCallback(_follow);
  }

  /// After each picture, because anything can have moved them. It asks for none itself.
  void _follow(Duration _) {
    if (!mounted) return;
    WidgetsBinding.instance.addPostFrameCallback(_follow);
    final free = <Rect>[];
    Rect? full;
    for (final one in _RenderGrip._all) {
      final seen = one.hasSize ? seenOf(one) : Rect.zero;
      if (seen.isEmpty) continue;
      if (one.isFull) {
        full = seen;
      // While a menu is open, a click there closes it, and only the next one takes the window.
      } else if (!Above.isAnyOpen && !Over.covers(seen, one)) {
        free.add(seen);
      }
    }
    if (listEquals(free, _free) && full == _full && larger.value == _larger) return;
    _free = free;
    _full = full;
    _larger = larger.value;
    system.setFrame(free, full: full);
  }

  @override
  Widget build(BuildContext context) => widget.child;
}
