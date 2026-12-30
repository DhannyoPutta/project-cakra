// What a card of the board needs of a chart: how it shows, its numbers, and the card as a drawing.

import 'package:flutter/widgets.dart';

import '../../core/door.dart' show Json;
import '../../views/card_parts.dart' show CardNow, Charted;
import '../saving/drawing.dart';
import 'figure.dart';
import 'figure_view.dart';
import 'look.dart' show ChartLook;
import 'look.dart' as looks show styled;

ChartLook? _lookOf(Charted charted) => charted.look == null ? null : ChartLook(charted.look!);

/// The chart, or whatever else the core says that there is to see. What it is about stands as its first
/// line (`Charted.hasAbout`), without any room above it.
Widget figure(BuildContext context, Charted charted) {
  final Charted(:ask, :askImage) = charted;
  return FigureView(
    figure: Figure(charted.figure), title: charted.title, hasNote: charted.hasNote, look: _lookOf(charted), isShared: charted.isShared,
    ask: ask == null ? null : (row, signal) async => [for (final one in await ask([row.$1, row.$2], signal)) Said(one)],
    askImage: askImage == null ? null : (what: askImage.what, load: askImage.load), isSmall: charted.isSmall, isFar: charted.isFar,
  );
}

/// The figure as it shows, for its numbers.
Json styled(Charted charted) => switch (_lookOf(charted)) {
  null => charted.figure,
  final look => looks.styled(Figure(charted.figure), look, isShared: charted.isShared).json,
};

/// The card as SVG, without what only somebody with a pointer needs.
Future<String> drawing(CardNow card) async {
  card.isTaken.value = true;
  CardPieces? pieces;
  try {
    await WidgetsBinding.instance.endOfFrame;
    final around = card.around.currentContext;
    if (around == null || !around.mounted) throw StateError('The card is not there any more.');
    pieces = piecesOf(around);
  } finally {
    card.isTaken.value = false;
  }
  try {
    return await drawingOf(pieces, card.paper);
  } finally {
    pieces.dispose();
  }
}
