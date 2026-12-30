// chart_trial view PROJECT OUT            the first view of a project, and what is on it as JSON
// chart_trial cloud POINTS.csv OUT [speed]  the large chart: 200 random places, or how fast it is

import 'dart:convert';
import 'dart:io';
import 'dart:math';
import 'dart:ui' as ui;

import 'package:flutter/gestures.dart';
import 'package:flutter/rendering.dart';
import 'package:flutter/widgets.dart';

import 'chart.dart';
import 'cloud.dart';
import 'draw.dart';
import 'look.dart' as look;
import 'server.dart';
import 'speed.dart';
import 'view.dart';
import 'words.dart';

final _whole = GlobalKey();

void _show(Widget child, {Color back = look.panel}) => runApp(RepaintBoundary(
  key: _whole,
  child: ColoredBox(color: back, child: Directionality(textDirection: TextDirection.ltr, child: Align(alignment: Alignment.topLeft, child: OverflowBox(alignment: Alignment.topLeft, minWidth: 0, minHeight: 0, maxWidth: double.infinity, maxHeight: double.infinity, child: child)))),
));

Future<void> _nap(int time) => Future<void>.delayed(Duration(milliseconds: time));

Future<void> _picture(String file) async {
  final image = await (_whole.currentContext!.findRenderObject()! as RenderRepaintBoundary).toImage();
  File(file).writeAsBytesSync((await image.toByteData(format: ui.ImageByteFormat.png))!.buffer.asUint8List());
}

Future<void> main(List<String> args) async {
  WidgetsFlutterBinding.ensureInitialized();
  final [what, from, out, ...more] = args;
  try {
    await (what == 'view' ? _view(from, out) : _cloud(from, out, more.contains('speed')));
  } catch (error, trace) {
    File('$out.error').writeAsStringSync('$error\n$trace');
  }
  exit(0);
}

Future<void> _view(String project, String out) async {
  final (board, address) = await serve([project]);
  try {
    await _draw(Server(address), out);
  } finally {
    board.kill();
    await board.exitCode;
  }
}

Future<void> _draw(Server server, String out) async {
  await server.tabs();
  Map state = await server.get('/state');
  // The values of the results come a little later than the steps.
  bool isSoon(Map step) => step['kind'] != 'data' && (step['results'] as List).any((result) => result['type'] == 'value' && result['is_there'] == true) && (step['looks'] as List).isEmpty;
  for (var i = 0; i < 100 && (state['steps'] as List).any((step) => isSoon(step)); i++) {
    await _nap(50);
    state = await server.get('/state');
  }
  const width = 1361.0;
  final cards = await read(server, state['views'][0], state);
  final Map view = state['views'][0];
  _show(ViewPage(view['title'], cards, width: width));
  await _nap(1500);
  await _picture('$out.png');
  File('$out.json').writeAsStringSync(const JsonEncoder.withIndent(' ').convert({'title': view['title'], ..._seen(cards)}));
}

double _short(double value) => (value * 10).roundToDouble() / 10;
String _word(double value) => value.toStringAsFixed(1).replaceFirst(RegExp(r'\.0$'), '').replaceFirst(RegExp(r'^-0$'), '0');

/// The same words, places and paths as `check/page.ts` finds on the page.
Map _seen(List<Ready> cards) {
  final found = <Element>[];
  void find(Element element) {
    if (element.widget is CardView) found.add(element);
    element.visitChildren(find);
  }

  WidgetsBinding.instance.rootElement!.visitChildren(find);
  final start = (found.first.renderObject! as RenderBox).localToGlobal(Offset.zero);
  List<double> place(Offset at, Size size) => [at.dx - start.dx, at.dy - start.dy, size.width, size.height].map(_short).toList();
  return {'cards': [for (final (i, element) in found.indexed) () {
    final words = <Map>[], chart = cards[i].chart!;
    late Plot plot;
    late Offset corner;
    void walk(Element element) {
      if (element.widget case ChartView(plot: final own)) {
        plot = own;
        corner = (element.renderObject! as RenderBox).localToGlobal(Offset.zero);
        for (final (label, painter, at) in Drawing.placed(plot)) {
          words.add({'words': label.words, 'at': place(corner + at, painter.size)});
        }
        return;
      }
      if (element.renderObject case final RenderParagraph text when element.widget is RichText) {
        final plain = text.text.toPlainText().trim();
        if (plain != '') words.add({'words': plain, 'at': place(text.localToGlobal(Offset.zero), text.size)});
      }
      element.visitChildren(walk);
    }

    walk(element);
    final box = element.renderObject! as RenderBox;
    String spot(double x, double y) => '${_word(x)},${_word(y)}';
    return {
      'at': place(box.localToGlobal(Offset.zero), box.size), 'words': words, 'chart': place(corner, plot.size),
      'paths': [for (final mark in chart.marks)
        if (mark.way == 'line') {'is': 'line', 'd': [for (final run in runsOf(mark.points)) 'M${[for (final (at, value, _) in run) spot(plot.xOf(at), plot.yOf(value!))].join('L')}'].join()}
        else if (mark.way == 'bars') {'is': 'bars', 'boxes': [for (final Rect(:left, :top, :width, :height) in plot.boxes[mark]!) [left, top, width, height].map(_short).toList()]}],
      'across': plot.lines.map(_short).toList(),
      'tips': [for (final at in plot.ats) [plot.tell(at).head, for (final row in plot.tell(at).rows) '${row.name} ${row.words}'].join(', ')],
    };
  }()]};
}

Future<void> _cloud(String from, String out, bool isSpeed) async {
  final clock = Stopwatch()..start();
  final cloud = Cloud(Points.of(File(from)));
  final read = clock.elapsedMilliseconds;
  if (isSpeed) {
    _show(const SizedBox());
    await _nap(2500);
    final lines = ['${cloud.points.length} points, read and sorted in $read ms', await nothing()];
    _show(CloudView(cloud));
    await _nap(1500);
    lines.addAll(await speed(cloud));
    lines.add(await nothing().then((line) => line.replaceFirst('empty', 'rest 2')));
    File('$out.txt').writeAsStringSync('${lines.join('\n')}\n');
    return;
  }
  _show(CloudView(cloud));
  await _nap(800);
  final chance = Random(7), all = <Map>[];
  for (var i = 0; i < 400; i++) {
    // Any part of it, near and far, and then anywhere on it.
    final zoom = pow(2, chance.nextDouble() * 6).toDouble();
    cloud.show(zoom, Offset(-chance.nextDouble() * 1384 * (zoom - 1), -chance.nextDouble() * 876 * (zoom - 1)));
    final place = Offset((chance.nextDouble() * 1384).roundToDouble(), (chance.nextDouble() * 876).roundToDouble());
    GestureBinding.instance.handlePointerEvent(PointerHoverEvent(position: place));
    WidgetsBinding.instance.scheduleFrame();
    await WidgetsBinding.instance.endOfFrame;
    // What stands on the screen, and not what the chart thinks.
    final said = <String>[];
    void walk(Element element) {
      if (element.widget case Tip(:final told)) said.addAll([told.head, for (final row in told.rows) row.words]);
      element.visitChildren(walk);
    }

    WidgetsBinding.instance.rootElement!.visitChildren(walk);
    all.add({'x': place.dx, 'y': place.dy, 'zoom': zoom, 'at': [cloud.at.dx, cloud.at.dy], 'said': said});
  }
  File('$out.json').writeAsStringSync(jsonEncode({'about': {'left': cloud.points.left, 'low': cloud.points.low, 'perX': cloud.points.perX, 'perY': cloud.points.perY, 'bottom': 876, 'words': numberWords(1)}, 'places': all}));
  cloud.show(1, Offset.zero);
  GestureBinding.instance.handlePointerEvent(const PointerHoverEvent(position: Offset(640, 420)));
  await _nap(500);
  await _picture('$out.png');
}
