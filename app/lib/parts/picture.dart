// The small picture of a part. What is on it stands in `pictures.dart`.

import 'package:flutter/widgets.dart';

import '../look/colours.dart';
import '../look/path.dart';
import '../look/theme.dart';
import '../look/wear.dart';
import 'pictures.dart';

/// As wide as there is room. Without anything for `of`, it is empty.
class Picture extends StatelessWidget {
  const Picture({super.key, required this.of});

  /// The name of a part, such as `bar_chart`.
  final String of;

  @override
  Widget build(BuildContext context) =>
      AspectRatio(aspectRatio: 90 / 40, child: CustomPaint(painter: _PicturePainter(pictures[of] ?? const {}, Look.of(context).colours)));
}

class _PicturePainter extends CustomPainter {
  const _PicturePainter(this.small, this.colours);
  final Small small;
  final Colours colours;

  /// What lies on top comes last.
  static const _layers = ['grey', 'soft', 'greyLine', 'line', 'otherLine', 'other', 'main'];

  @override
  void paint(Canvas canvas, Size size) {
    canvas.scale(size.width / 90);
    for (final layer in _layers) {
      final path = small[layer];
      if (path == null || path.isEmpty) continue;
      final colour = switch (layer) {
        'grey' || 'greyLine' => colours.seriesGrey,
        'other' || 'otherLine' => colours.seriesOrange,
        'soft' => colours.seriesBlue.withValues(alpha: 0.4),
        _ => colours.seriesBlue,
      };
      canvas.drawPath(pathOf(path), Paint()
        ..color = colour
        ..style = layer == 'line' || layer.endsWith('Line') ? PaintingStyle.stroke : PaintingStyle.fill
        ..strokeWidth = Shapes.linePicture);
    }
  }

  @override
  bool shouldRepaint(_PicturePainter old) => old.small != small || old.colours != colours;
}
