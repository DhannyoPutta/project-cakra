// What the parts of the app draw for each other: a card of a view, a picture, and a page that a step
// made. All of it can come from a stranger, so nothing of it runs here.

import 'dart:typed_data';

import 'package:flutter/widgets.dart';

import 'core/here.dart';
import 'panel/seen.dart' show Seen;
import 'panel/sift.dart' show Rows;
import 'panel/table.dart';
import 'parts/chart/figure.dart';
import 'parts/chart/figure_view.dart';
import 'parts/chart/look.dart';
import 'parts/saving/save.dart' show Files;
import 'parts/scrolled.dart' show Note;
import 'state.dart' hide Said, cardOf;
import 'system/system.dart';
import 'viewer/shown_page.dart';
import 'views/card_parts.dart';
import 'views/view_card.dart' show OwnPicture, ViewCard;
import 'views/views.dart' show Shown;

/// Lets the user say where a file goes.
class _Chosen implements Files {
  const _Chosen();

  @override
  Future<void> give(String name, Uint8List bytes) async => await system.saveFile('Save', name: name, bytes: () => bytes);
}

Figure _styled(Charted charted) => switch (charted.look) {
  null => Figure(charted.figure),
  final look => styled(Figure(charted.figure), ChartLook(look), isShared: charted.isShared),
};

final cardParts = CardParts(
  figure: (context, charted) => FigureView(
    figure: Figure(charted.figure), title: charted.title, hasNote: charted.hasNote, look: charted.look == null ? null : ChartLook(charted.look!), isShared: charted.isShared,
    isSmall: charted.isSmall, isFar: charted.isFar, askImage: charted.askImage,
    ask: switch (charted.ask) { null => null, final ask => (row, signal) async => [for (final said in await ask([row.$1, row.$2], signal)) Said(said)] },
  ),
  table: (context, rows) => TableGrid(Rows(rows)), page: (context, page) => ShownPage(page.bytes, name: '${page.result} of ${page.step}'), files: const _Chosen(),
  styled: (charted) => _styled(charted).json, drawing: (card) async => '',
);

Widget cardOf(BuildContext context, Shown card, {required Project state, required Set<String> coming}) => ViewCard(shows: card, state: state, coming: coming, parts: cardParts);

/// A result that is a page or a drawing.
Widget pageOf(Seen step, Result result) => Load<Uint8List>(
  what: (result.name, step.version), load: (server, signal) => server.fetchFile(step.name, result.name, signal: signal),
  builder: (context, bytes, problem) => problem != null ? Note(sentence(problem)) : bytes == null ? const SizedBox() : ShownPage(bytes, name: '${result.name} of ${step.name}'),
);

Widget pictureOf(BuildContext context, ({String step, String? result, String what, String about}) picture) => Load<Uint8List>(
  what: picture.what, load: (server, signal) => server.fetchFile(picture.step, picture.result, signal: signal),
  builder: (context, bytes, problem) => problem != null ? Note(sentence(problem)) : bytes == null ? const SizedBox() : OwnPicture(bytes, words: picture.about),
);
