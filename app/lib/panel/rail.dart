// What is left of an area on the left or on the right while it is folded: how to open it, and the
// names of its tabs, which open it too.

import 'package:flutter/widgets.dart';

import '../look/theme.dart';
import '../look/wear.dart';
import '../parts/panel.dart';
import '../parts/press.dart';
import 'room.dart';

class Rail extends StatelessWidget {
  const Rail({super.key, required this.bar, required this.tabs, required this.onOpen});
  final BarOf bar;
  final List<String> tabs;

  /// Opens the area with this tab.
  final ValueChanged<String> onOpen;

  @override
  Widget build(BuildContext context) {
    final colours = Look.of(context).colours;
    return Semantics(container: true, explicitChildNodes: true, label: tabs.join(', '), child: Panel(padding: EdgeInsets.zero, child: SingleChildScrollView(
      primary: false, padding: const EdgeInsets.symmetric(vertical: 7),
      child: Column(children: [
        bar.buttons(tabs.first),
        Container(width: 18, height: Shapes.line, margin: const EdgeInsets.symmetric(vertical: 7), color: colours.edge),
        for (final tab in tabs)
          Listener(onPointerDown: (event) => bar.onTakeTab(event, tab), child: Press(
            about: 'Open $tab', onPress: () => onOpen(tab), ring: -Shapes.focus,
            builder: (context, now) => Container(
              width: Heights.row, padding: const EdgeInsets.symmetric(vertical: 10), alignment: Alignment.center,
              decoration: BoxDecoration(color: now.isOver ? colours.hover : null, borderRadius: BorderRadius.circular(Shapes.roundButton)),
              // On both sides, the letters stand with their feet to the cards.
              child: RotatedBox(quarterTurns: bar.side == 'left' ? 3 : 1, child: Text(
                tab, maxLines: 1, softWrap: false, style: Look.of(context).words(size: Fonts.calm, line: 19, colour: now.isOver ? colours.text : colours.soft),
              )),
            ),
          )),
      ]),
    )));
  }
}
