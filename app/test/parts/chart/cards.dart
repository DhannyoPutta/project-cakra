// Every ready-made part on a card, as the Views of the board show them. `gallery.json` has what the real
// core says about each, and what the box has to say there, worked out by hand.

import 'dart:convert';
import 'dart:io';
import 'dart:typed_data';

import 'package:cakrawala_app/look/theme.dart';
import 'package:cakrawala_app/look/wear.dart';
import 'package:cakrawala_app/parts/chart/figure.dart';
import 'package:cakrawala_app/parts/chart/figure_view.dart';
import 'package:cakrawala_app/parts/chart/look.dart';
import 'package:cakrawala_app/parts/chart/marked_view.dart';
import 'package:cakrawala_app/parts/chart/plot.dart' show AskRow;
import 'package:flutter/widgets.dart';
import 'package:flutter_test/flutter_test.dart';

final _all = jsonDecode(File('test/parts/chart/gallery.json').readAsStringSync()) as Map<String, dynamic>;

typedef Point = ({double across, double down, String told});

/// One part, and the answers of it that somebody worked out.
extension type Example(Map<String, dynamic> _json) {
  String get title => _json['title'] as String;
  Figure get figure => Figure(_json['figure'] as Map<String, dynamic>);
  ChartLook? get look => _json['look'] == null ? null : ChartLook(_json['look'] as Map<String, dynamic>);
  Map<String, dynamic> get _answers => _json['answers'] as Map<String, dynamic>;
  String? get about => _answers['about'] as String?;
  String? get now => _answers['now'] as String?;
  String? get legend => _answers['legend'] as String?;
  String? get says => _answers['says'] as String?;
  String? get table => _answers['table'] as String?;
  List<Point> get points => [
    for (final [across as num, down as num, told as String] in (_answers['points'] as List? ?? const []).cast<List<dynamic>>())
      (across: across.toDouble(), down: down.toDouble(), told: told),
  ];
}

final examples = [for (final one in _all['figures'] as List) Example(one as Map<String, dynamic>)];
Example exampleOf(String title) => examples.firstWhere((one) => one.title == title);

final _images = (_all['images'] as Map<String, dynamic>).map((file, words) => MapEntry(file, base64Decode(words as String)));

/// The images of the test project, of which each step has its own names.
Future<Uint8List> imageAt(String of, String? file, Object? signal) async => _images[file == null ? 'photo.png' : 'photos/$file']!;
const AskImage askImage = (what: 'saved again', load: imageAt);

/// A card of the usual width with a part on it.
class PartCard extends StatelessWidget {
  const PartCard(this.example, {super.key, this.ask, this.images = askImage, this.isSmall = false, this.isFar = false});
  final Example example;
  final AskRow? ask;
  final AskImage images;
  final bool isSmall, isFar;

  @override
  Widget build(BuildContext context) {
    final look = Look.of(context);
    return Container(
      width: 370,
      padding: const EdgeInsets.fromLTRB(16, 12, 16, 12),
      decoration: BoxDecoration(color: look.colours.card, borderRadius: BorderRadius.circular(8)),
      child: Column(crossAxisAlignment: CrossAxisAlignment.stretch, mainAxisSize: MainAxisSize.min, children: [
        Text(example.title, style: look.words(size: 15, line: 20, weight: Fonts.strong)),
        FigureView(figure: example.figure, title: example.title, look: example.look, askImage: images, ask: ask, isSmall: isSmall, isFar: isFar, above: 8),
      ]),
    );
  }
}

/// These cards in rows of three.
class Cards extends StatelessWidget {
  const Cards(this.shown, {super.key});
  final List<Example> shown;

  @override
  Widget build(BuildContext context) => Align(
    alignment: Alignment.topLeft,
    child: Padding(
      padding: const EdgeInsets.all(8),
      child: Column(crossAxisAlignment: CrossAxisAlignment.start, mainAxisSize: MainAxisSize.min, spacing: 16, children: [
        for (var i = 0; i < shown.length; i += 3)
          Row(crossAxisAlignment: CrossAxisAlignment.start, mainAxisSize: MainAxisSize.min, spacing: 16, children: [
            for (final one in shown.skip(i).take(3)) PartCard(one),
          ]),
      ]),
    ),
  );
}

/// Waits until the images are read and can be seen.
Future<void> images(WidgetTester tester) async {
  for (var i = 0; i < 4; i++) {
    await tester.runAsync(() => Future<void>.delayed(const Duration(milliseconds: 30)));
    await tester.pump();
  }
}
