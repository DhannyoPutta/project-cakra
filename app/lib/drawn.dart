// What the parts of the app draw for each other: a card of a view, a picture, and a page that a step
// made. All of it can come from a stranger, so nothing of it runs here.

import 'dart:typed_data';

import 'package:flutter/widgets.dart';

import 'core/here.dart';
import 'panel/seen.dart' show Seen;
import 'panel/sift.dart' show Rows;
import 'panel/table.dart';
import 'parts/chart/for_cards.dart' as charts;
import 'parts/saving/save.dart' show Files;
import 'parts/scrolled.dart' show Note;
import 'state.dart' hide cardOf;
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

final cardParts = CardParts(
  figure: charts.figure, styled: charts.styled, drawing: charts.drawing, files: const _Chosen(), table: (context, rows) => TableGrid(Rows(rows)),
  page: (context, page) => ShownPage(page.bytes, name: '${page.result} of ${page.step}'),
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
