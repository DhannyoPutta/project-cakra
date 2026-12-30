// What stands on a card and is drawn by other parts of the app: charts, tables, and pages or drawings
// that a step made. Whoever puts the screens together gives them.

import 'dart:typed_data';
import 'dart:ui' show ImageByteFormat, PictureRecorder;

import 'package:flutter/rendering.dart';
import 'package:flutter/widgets.dart';

import '../core/door.dart';
import '../parts/saving/save.dart';

/// Gives what else the row of a point has.
typedef AskRow = Future<List<Json>> Function(Object at, Signal signal);

/// Gives an image of the result `of`. `what` is another one when the images can be other ones.
typedef AskImage = ({String what, Future<Uint8List> Function(String of, String? file, Signal signal) load});

/// A chart with all that it is drawn with. It is the same one as long as nothing about it changed.
class Charted {
  const Charted({
    required this.figure, required this.title, required this.hasNote, required this.look, required this.isShared, required this.isSmall, this.isFar = false, this.ask,
    this.askImage,
  });

  /// As the core gives it (`parts/chart/figure.dart`).
  final Json figure;
  final String title;

  /// What somebody wrote below the title. Without it, the figure says what is measured.
  final bool hasNote;

  /// How it looks where it is not as usual (`parts/chart/look.dart`).
  final Json? look;

  /// Whether other charts have the same look, which can have names that are not in this one.
  final bool isShared;

  /// On the canvas: lower, without the line of values below, and a drag is not for the chart.
  /// `isFar` is with the canvas far away. Then nobody can read its small words, so they do not show.
  final bool isSmall, isFar;
  final AskRow? ask;
  final AskImage? askImage;

  /// Whether it begins with a line about itself. That one stands as close to the title as a note.
  bool get hasAbout {
    final isSaid = hasNote || figure['is'] == 'number';
    return (!isSaid && (figure['about'] as String? ?? '').isNotEmpty) || (figure['left_out'] as List? ?? const []).any((words) => words != '');
  }
}

/// What a card shows now, for whoever saves it.
class CardNow {
  /// Around what belongs into a picture of it.
  final around = GlobalKey();
  Charted? charted;

  /// Behind it. On the canvas, that is its frame.
  Color paper = const Color(0xffffffff);

  /// While a picture is made, nothing shows that only somebody with a pointer needs.
  final isTaken = ValueNotifier(false);

  void dispose() => isTaken.dispose();

  Future<Uint8List?> picture() async {
    isTaken.value = true;
    try {
      await WidgetsBinding.instance.endOfFrame;
      final place = around.currentContext?.findRenderObject();
      if (place is! RenderRepaintBoundary) return null;
      final seen = await place.toImage(pixelRatio: sharp), recorder = PictureRecorder();
      Canvas(recorder)
        ..drawColor(paper, BlendMode.src)
        ..drawImage(seen, Offset.zero, Paint());
      final drawn = recorder.endRecording(), image = await drawn.toImage(seen.width, seen.height);
      try {
        return (await image.toByteData(format: ImageByteFormat.png))?.buffer.asUint8List();
      } finally {
        seen.dispose();
        drawn.dispose();
        image.dispose();
      }
    } finally {
      isTaken.value = false;
    }
  }
}

class CardParts {
  const CardParts({required this.figure, required this.table, required this.page, required this.files, required this.styled, required this.drawing});

  final Widget Function(BuildContext context, Charted charted) figure;

  /// The rows of a table as the core gives them, only to look at.
  final Widget Function(BuildContext context, Json rows) table;

  /// What a step made and what can hold a program, such as a drawing in SVG. It never shows by itself
  /// here. `type` is the type of the result.
  final Widget Function(BuildContext context, ({String step, String result, String type, Uint8List bytes}) page) page;
  final Files files;

  /// The figure with its look, for its numbers.
  final Json Function(Charted charted) styled;

  /// The card as SVG.
  final Future<String> Function(CardNow card) drawing;

  /// Nothing if it was saved, or why not.
  Future<String?> give(CardNow card, {required String title, required String way}) {
    final charted = card.charted;
    return save(files, title: title, way: way, figure: charted == null ? null : styled(charted), shot: (picture: card.picture, drawing: () => drawing(card)));
  }
}
