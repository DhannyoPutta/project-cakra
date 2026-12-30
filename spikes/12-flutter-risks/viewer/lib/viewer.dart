// The place of the closed viewer among the widgets.

import 'package:flutter/rendering.dart';
import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';

const _viewer = MethodChannel('cakrawala/viewer');

/// Shows one page of another tool. The page is on top of everything that Flutter draws in this place.
class ClosedViewer extends StatefulWidget {
  const ClosedViewer(this.page, {super.key, this.said});
  final String page;
  final void Function(String)? said;

  @override
  State<ClosedViewer> createState() => _ClosedViewerState();
}

class _ClosedViewerState extends State<ClosedViewer> {
  Map<String, int>? _place;

  @override
  void initState() {
    super.initState();
    _viewer.setMethodCallHandler((call) async => widget.said?.call(call.arguments));
  }

  @override
  void didUpdateWidget(ClosedViewer old) {
    super.didUpdateWidget(old);
    if (old.page != widget.page) _viewer.invokeMethod('show', {..._place!, 'page': widget.page});
  }

  @override
  void dispose() {
    _viewer.invokeMethod('hide');
    super.dispose();
  }

  void _is(Rect at) {
    final scale = View.of(context).devicePixelRatio;
    final place = {
      'left': (at.left * scale).round(), 'top': (at.top * scale).round(),
      'right': (at.right * scale).round(), 'bottom': (at.bottom * scale).round(),
    };
    final isNew = _place == null;
    _place = place;
    _viewer.invokeMethod(isNew ? 'show' : 'move', isNew ? {...place, 'page': widget.page} : place);
  }

  @override
  Widget build(BuildContext context) => _Place(_is);
}

class _Place extends LeafRenderObjectWidget {
  const _Place(this.told);
  final void Function(Rect) told;
  @override
  RenderObject createRenderObject(BuildContext context) => _RenderPlace(told);
}

class _RenderPlace extends RenderBox {
  _RenderPlace(this.told);
  final void Function(Rect) told;
  Rect? _last;

  @override
  bool get sizedByParent => true;
  @override
  Size computeDryLayout(BoxConstraints constraints) => constraints.biggest;

  @override
  void paint(PaintingContext context, Offset offset) {
    final at = localToGlobal(Offset.zero) & size;
    if (at == _last) return;
    _last = at;
    WidgetsBinding.instance.addPostFrameCallback((_) => told(at));
  }
}

/// For the test only.
Future<String> tool(String method, String words) async =>
    await _viewer.invokeMethod<String>('tool', {'method': method, 'words': words}) ?? '';
