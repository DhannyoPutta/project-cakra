// Pictures of cups, plates, spoons and teapots that are made up, so that a wall of them looks like one.

import 'dart:math';
import 'dart:typed_data';
import 'dart:ui' as ui;

import 'package:flutter/painting.dart';

const labels = ['cup', 'plate', 'spoon', 'teapot'];

/// A few of each, by the name of the file: `cup/12.png`.
Future<Uint8List Function(String name)> photosOf({int each = 6}) async {
  final all = {for (final label in labels) label: [for (var i = 0; i < each; i++) await _photo(label, i)]};
  return (name) {
    final label = labels.firstWhere(name.startsWith, orElse: () => labels.first), number = int.tryParse(RegExp(r'\d+').firstMatch(name)?[0] ?? '0') ?? 0;
    return all[label]![number % each];
  };
}

Future<Uint8List> _photo(String label, int number) async {
  final chance = Random(number * 7 + label.length), recorder = ui.PictureRecorder(), canvas = Canvas(recorder);
  final ground = HSLColor.fromAHSL(1, 20 + chance.nextDouble() * 40, 0.2, 0.25 + chance.nextDouble() * 0.4).toColor();
  final thing = Paint()..color = HSLColor.fromAHSL(1, chance.nextDouble() * 360, 0.35, 0.75).toColor();
  final line = Paint()
    ..color = thing.color
    ..style = PaintingStyle.stroke
    ..strokeWidth = 14;
  canvas
    ..drawRect(const Rect.fromLTWH(0, 0, 320, 240), Paint()..color = ground)
    ..translate(160 + chance.nextDouble() * 40 - 20, 120 + chance.nextDouble() * 30 - 15)
    ..rotate(chance.nextDouble() * 0.5 - 0.25);
  switch (label) {
    case 'cup':
      canvas
        ..drawRRect(RRect.fromRectAndCorners(const Rect.fromLTWH(-45, -40, 90, 85), bottomLeft: const Radius.circular(30), bottomRight: const Radius.circular(30)), thing)
        ..drawCircle(const Offset(52, 0), 22, line);
    case 'plate':
      canvas
        ..drawOval(const Rect.fromLTWH(-90, -60, 180, 120), thing)
        ..drawOval(const Rect.fromLTWH(-55, -35, 110, 70), Paint()..color = const Color(0x33000000));
    case 'spoon':
      canvas
        ..drawOval(const Rect.fromLTWH(-90, -25, 65, 50), thing)
        ..drawLine(const Offset(-30, 0), const Offset(95, 0), line);
    default:
      canvas
        ..drawOval(const Rect.fromLTWH(-60, -40, 120, 90), thing)
        ..drawLine(const Offset(55, 10), const Offset(95, -30), line)
        ..drawCircle(const Offset(0, -48), 10, thing);
  }
  final image = await recorder.endRecording().toImage(320, 240), bytes = await image.toByteData(format: ui.ImageByteFormat.png);
  image.dispose();
  return bytes!.buffer.asUint8List();
}
