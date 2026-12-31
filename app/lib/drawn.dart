// What the parts of the app draw for each other: a card of a view, a picture, and a page that a step
// made. All of it can come from a stranger, so nothing of it runs here.

import 'dart:async';
import 'dart:typed_data';

import 'package:flutter/widgets.dart';

import 'clean.dart';
import 'core/door.dart' show wordsOf;
import 'core/here.dart';
import 'giving/give_menu.dart';
import 'look/theme.dart';
import 'panel/seen.dart' show Seen;
import 'panel/sift.dart' show Rows;
import 'panel/table.dart';
import 'parts/chart/for_cards.dart' as charts;
import 'parts/saving/save.dart' show Files;
import 'parts/scrolled.dart' show Note;
import 'pictures/picture_of.dart' as svg;
import 'pictures/svg.dart';
import 'pictures/xml.dart' show isSvg;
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
  page: (context, page) => _pageOr(page.bytes, '${page.result} of ${page.step}'),
);

Widget cardOf(BuildContext context, Shown card, {required Project state, required Set<String> coming, ({CardNow card, Widget? more})? signs}) =>
    ViewCard(shows: card, state: state, coming: coming, parts: cardParts, card: signs?.card, more: signs?.more);

/// A result that is a page or a drawing.
Widget pageOf(Seen step, Result result) => Load<Uint8List>(
  what: (result.name, step.version), load: (server, signal) => server.fetchFile(step.name, result.name, signal: signal),
  builder: (context, bytes, problem) => problem != null ? Note(sentence(problem)) : bytes == null ? const SizedBox() : _pageOr(bytes, '${result.name} of ${step.name}'),
);

Widget _pageOr(Uint8List bytes, String words) => isSvg(bytes) ? Drawn(bytes, words: words) : _Page(bytes, words: words);

/// A page in its closed viewer. It can go to the browser too, without everything that could reach
/// the network.
class _Page extends StatefulWidget {
  const _Page(this.bytes, {required this.words});
  final Uint8List bytes;
  final String words;

  @override
  State<_Page> createState() => _PageState();
}

class _PageState extends State<_Page> {
  String? _why;

  Future<void> _open() async {
    String? why;
    try {
      await system.openOurs(await placePage(Here.of(context).door, widget.bytes));
    } on Object catch (error) {
      why = wordsOf(error);
    }
    if (mounted) setState(() => _why = why);
  }

  @override
  Widget build(BuildContext context) => Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
    if (_why case final why?) Note(sentence(why)),
    Expanded(child: ShownPage(widget.bytes, name: widget.words, onBrowser: () => unawaited(_open()))),
  ]);
}

Widget pictureOf(BuildContext context, ({String step, String? result, String what, String about}) picture) => Load<Uint8List>(
  what: picture.what, load: (server, signal) => server.fetchFile(picture.step, picture.result, signal: signal),
  builder: (context, bytes, problem) {
    if (problem != null) return Note(sentence(problem));
    if (bytes == null) return const SizedBox();
    final give = givePicture(bytes, what: ('picture', picture.what), name: [picture.step, ?picture.result].join('-'), about: picture.about);
    return isSvg(bytes) ? GiveMenu(give: give, child: Drawn(bytes, words: picture.about)) : OwnPicture(bytes, words: picture.about, give: give);
  },
);

/// A drawing in SVG, in its own size as long as there is room. It is read once.
class Drawn extends StatefulWidget {
  const Drawn(this.bytes, {super.key, required this.words});
  final Uint8List bytes;

  /// What a screen reader says.
  final String words;

  @override
  State<Drawn> createState() => _DrawnState();
}

class _DrawnState extends State<Drawn> {
  ({Drawing? drawing, String? wrong})? _read;

  @override
  void initState() {
    super.initState();
    unawaited(_load());
  }

  @override
  void didUpdateWidget(Drawn old) {
    super.didUpdateWidget(old);
    if (!identical(old.bytes, widget.bytes)) unawaited(_load());
  }

  Future<void> _load() async {
    final bytes = widget.bytes, read = await readSvg(bytes);
    // Another one came in the meantime, or nobody waits any more.
    if (!mounted || !identical(bytes, widget.bytes)) return read.drawing?.dispose();
    final before = _read?.drawing;
    setState(() => _read = read);
    before?.dispose();
  }

  @override
  void dispose() {
    _read?.drawing?.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final read = _read;
    if (read == null) return const SizedBox();
    final (:drawing, :wrong) = read;
    if (drawing == null) return Note('This drawing cannot be shown: ${wrong ?? 'nobody knows why'}.');
    final Drawing(:size, :missing) = drawing;
    return Column(crossAxisAlignment: CrossAxisAlignment.start, mainAxisSize: MainAxisSize.min, children: [
      if (missing.isNotEmpty) Note('Not everything of it shows here: ${missing.join(', ')}.'),
      Flexible(child: ConstrainedBox(
        constraints: BoxConstraints.loose(size),
        child: ClipRRect(borderRadius: BorderRadius.circular(Shapes.roundWell), child: AspectRatio(aspectRatio: size.aspectRatio, child: svg.PictureOf(drawing, label: widget.words))),
      )),
    ]);
  }
}
