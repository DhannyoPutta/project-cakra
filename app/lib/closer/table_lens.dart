// A table on the stage: the same one as in the panel, with more room.

import 'package:flutter/widgets.dart';

import '../core/door.dart';
import '../core/here.dart';
import '../parts/scrolled.dart';
import '../state.dart' show large, sentence;
import 'around.dart';
import 'lens.dart';

/// Gives the widget for the table of a step, which needs more of the board than a lens has.
class TableHere extends InheritedWidget {
  const TableHere({super.key, required this.table, required super.child});
  final Widget Function(String step, String result) table;

  @override
  bool updateShouldNotify(TableHere old) => true;
}

class TableLens extends Lens {
  TableLens(this.step, this.result);
  final String step, result;

  @override
  String get words => 'a table';

  @override
  Widget stage(BuildContext context) => context.dependOnInheritedWidgetOfExactType<TableHere>()!.table(step, result);

  @override
  Widget groups(BuildContext context) => Load<Json>(
    what: (step, result), load: (server, signal) => server.read(step, 'rows', about: {'result': result, 'from': 0, 'most': 1}, signal: signal),
    builder: (context, value, problem) => sideOf(about: 'What is in it', [
      if (problem != null) Note(sentence(large(problem)))
      else if (value != null) ...[
        const SideTitle('Columns'),
        for (final one in (value['columns'] as List).cast<Json>()) SideRow(one['name'], many: '${one['type']}'.toLowerCase(), isCode: true, onPress: null),
      ],
    ]),
  );

  @override
  Widget overview(BuildContext context) => sideOf(const [Note('The strip with all of it is for files. A table scrolls above.')]);

  @override
  Widget picked(BuildContext context) => sideOf(const [Note('Rows cannot be picked here yet.')]);
}
