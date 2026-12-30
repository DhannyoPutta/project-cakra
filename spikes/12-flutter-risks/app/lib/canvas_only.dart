import 'package:flutter/widgets.dart';

import 'cards.dart';
import 'scene.dart';

/// Only the canvas, with made-up cards.
class Cards extends StatelessWidget {
  const Cards(this.scene, {super.key});
  final Scene scene;

  static Scene of(Map<String, dynamic> made) => Scene()
    ..show(
      [for (final Map<String, dynamic> card in made['cards']) Card.of(card)],
      [for (final Map<String, dynamic> wire in made['wires']) Wire.of(wire)],
      {for (final MapEntry(:key, :value) in (made['places'] as Map<String, dynamic>).entries) key: Offset((value['x'] as num).toDouble(), (value['y'] as num).toDouble())},
    );

  @override
  Widget build(BuildContext context) => BoardView(scene);
}
