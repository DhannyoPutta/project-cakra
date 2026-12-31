// Whether the canvas is far away. A board can have many charts, and when a zoom ends, all of them
// look different at once. So nothing is built or laid out again for that: what one cannot read from
// there only listens, and is painted or not.

import 'package:flutter/foundation.dart';
import 'package:flutter/rendering.dart';
import 'package:flutter/widgets.dart';

/// Around the cards of the canvas. Anywhere else, nothing is far away.
class Far extends StatefulWidget {
  const Far({super.key, required this.isFar, required this.child});
  final bool isFar;
  final Widget child;

  /// Whether it is so far away that nobody can read small words. Whoever asks is built again when that changes.
  static bool of(BuildContext context) => context.dependOnInheritedWidgetOfExactType<_Scope>()?.isFar ?? false;

  /// The same for whoever only paints.
  static ValueListenable<bool> heardIn(BuildContext context) => context.getInheritedWidgetOfExactType<_Scope>()?.heard ?? const AlwaysStoppedAnimation(false);

  @override
  State<Far> createState() => _FarState();
}

class _FarState extends State<Far> {
  late final _heard = ValueNotifier(widget.isFar);

  @override
  void didUpdateWidget(Far old) {
    super.didUpdateWidget(old);
    _heard.value = widget.isFar;
  }

  @override
  void dispose() {
    _heard.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) => _Scope(isFar: widget.isFar, heard: _heard, child: widget.child);
}

class _Scope extends InheritedWidget {
  const _Scope({required this.isFar, required this.heard, required super.child});
  final bool isFar;
  final ValueListenable<bool> heard;

  @override
  bool updateShouldNotify(_Scope old) => old.isFar != isFar;
}

/// What nobody can read from far away. It keeps its room, so that nothing moves when the canvas comes closer.
class Near extends SingleChildRenderObjectWidget {
  const Near({super.key, required super.child});

  @override
  RenderObject createRenderObject(BuildContext context) => _RenderNear(Far.heardIn(context));
  @override
  void updateRenderObject(BuildContext context, RenderObject renderObject) => (renderObject as _RenderNear).isFar = Far.heardIn(context);
}

class _RenderNear extends RenderProxyBox {
  _RenderNear(this._isFar);

  ValueListenable<bool> _isFar;
  set isFar(ValueListenable<bool> isFar) {
    if (isFar == _isFar) return;
    if (attached) _isFar.removeListener(_change);
    _isFar = isFar;
    if (attached) _isFar.addListener(_change);
    _change();
  }

  void _change() {
    markNeedsPaint();
    markNeedsSemanticsUpdate();
  }

  @override
  void attach(PipelineOwner owner) {
    super.attach(owner);
    _isFar.addListener(_change);
  }

  @override
  void detach() {
    _isFar.removeListener(_change);
    super.detach();
  }

  @override
  bool hitTest(BoxHitTestResult result, {required Offset position}) => !_isFar.value && super.hitTest(result, position: position);

  @override
  void paint(PaintingContext context, Offset offset) => _isFar.value ? null : super.paint(context, offset);

  @override
  void visitChildrenForSemantics(RenderObjectVisitor visitor) => _isFar.value ? null : super.visitChildrenForSemantics(visitor);
}
