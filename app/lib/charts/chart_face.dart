// What is on the card of a chart on the canvas. It draws itself again when its step has run, and
// starts nothing.

import 'package:flutter/rendering.dart';
import 'package:flutter/widgets.dart' hide View;

import '../look/theme.dart';
import '../look/wear.dart';
import '../state.dart';
import '../views/acts.dart';
import '../views/card_parts.dart';
import '../views/view_card.dart';
import '../views/views.dart' hide Column;
import 'charts.dart';

typedef ChartActs = ({ValueChanged<View> onChange, ValueChanged<View> onDelete, bool isSending});

class ChartFace extends StatelessWidget {
  const ChartFace({super.key, required this.chart, required this.title, required this.state, required this.parts, required this.onHeight, this.acts, this.isFar = false});
  final View chart;
  final String title;
  final Project state;
  final CardParts parts;

  /// Its height is another one now, in pixels (`heightFor`). It is called after the frame, with the
  /// name that the card has on the canvas.
  final void Function(String id, double pixels) onHeight;

  /// Without these, one can only look at it, such as in an earlier run.
  final ChartActs? acts;

  /// The canvas is so far away that nobody can read it.
  final bool isFar;

  @override
  Widget build(BuildContext context) {
    // Nothing can be done with a file that nobody could read, or whose name is none of a chart.
    final acts = chart.version.isEmpty ? null : this.acts;
    final wrong = cardIn(chart).wrong, id = idOf(chart.name), look = Look.of(context), shows = chart.cards.firstOrNull?.changed({'title': title});
    final saves = wrong == null ? savesAs(shows!) : null;
    return Acts(
      name: 'the chart $title', about: '$id ${chart.version}', onChange: wrong == null ? () => acts!.onChange(chart) : null, onDelete: () => acts!.onDelete(chart),
      isSending: acts?.isSending ?? false, saves: saves, onSave: (card, way) => parts.give(card, title: saves!, way: way),
      // Its own height counts and not the one of the card, which follows it.
      builder: (context, now, more, below) => ClipRect(child: Stack(children: [
        Positioned.fill(child: OverflowBox(alignment: Alignment.topLeft, minHeight: 0, maxHeight: double.infinity, child: _Measured(
          onHeight: (pixels) => onHeight(id, pixels),
          child: RepaintBoundary(key: now.around, child: Padding(
            padding: const EdgeInsets.fromLTRB(10, 8, 10, 10),
            child: wrong == null
                ? ViewCard(shows: shows!, state: state, parts: parts, card: now, more: acts == null ? null : more, isSmall: true, isFar: isFar)
                : Column(crossAxisAlignment: CrossAxisAlignment.stretch, mainAxisSize: MainAxisSize.min, spacing: 6, children: [
                    Seen(isFar: isFar, child: TitleLine(title, more: acts == null ? null : more, isSmall: true)), Seen(isFar: isFar, child: WrongWords.of(wrong)),
                  ]),
          )),
        ))),
        // A question about the chart lies on it, so that no other card moves for that.
        if (acts != null && below != null) Positioned(left: 1, right: 1, bottom: 1, child: Container(
          padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 8),
          decoration: BoxDecoration(color: look.colours.card, borderRadius: BorderRadius.circular(Shapes.round)),
          foregroundDecoration: BoxDecoration(border: Border(top: BorderSide(color: look.colours.edge, width: Shapes.line))),
          child: below,
        )),
      ])),
    );
  }
}

class _Measured extends SingleChildRenderObjectWidget {
  const _Measured({required this.onHeight, required super.child});
  final ValueChanged<double> onHeight;

  @override
  RenderObject createRenderObject(BuildContext context) => _RenderMeasured(onHeight);

  @override
  void updateRenderObject(BuildContext context, RenderObject renderObject) => (renderObject as _RenderMeasured).onHeight = onHeight;
}

class _RenderMeasured extends RenderProxyBox {
  _RenderMeasured(this.onHeight);
  ValueChanged<double> onHeight;
  double? _told;

  @override
  void performLayout() {
    super.performLayout();
    if (size.height == _told) return;
    _told = size.height;
    // Whoever hears it lays out the canvas again, which is not possible now.
    WidgetsBinding.instance.addPostFrameCallback((_) {
      if (attached && _told != null) onHeight(_told!);
    });
  }
}
