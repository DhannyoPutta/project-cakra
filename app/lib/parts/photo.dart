// A picture out of a project. A tiny file can say that it is huge and would fill the memory, so its
// sides are read before anything of it is decoded.

import 'dart:math';
import 'dart:ui' as ui;

import 'package:flutter/foundation.dart';
import 'package:flutter/widgets.dart';

import '../look/wear.dart' show Look;
import '../state.dart' show inGroups;

/// No picture with more points than this is decoded.
const mostPoints = 60000000;

/// The longer side of what is kept of a larger one. No window is wider than that by much.
const _longest = 4096;

class TooLarge implements Exception {
  const TooLarge(this.width, this.height);
  final int width, height;

  @override
  String toString() => 'This picture is too large to show here: ${inGroups(width)} x ${inGroups(height)}.';
}

ui.TargetImageSize _sizeFor(int width, int height, int longest) {
  if (width * height > mostPoints) throw TooLarge(width, height);
  final scale = longest / max(width, height);
  return scale >= 1 ? const ui.TargetImageSize() : ui.TargetImageSize(width: max(1, (width * scale).round()), height: max(1, (height * scale).round()));
}

/// Reads a picture with sides up to `longest`, and says which size the file has. Throws `TooLarge`,
/// or something else if it is broken.
Future<({ui.Image image, Size size})> readPhoto(Uint8List file, {required int longest}) async {
  var size = Size.zero;
  final codec = await ui.instantiateImageCodecWithSize(await ui.ImmutableBuffer.fromUint8List(file), getTargetSize: (width, height) {
    size = Size(width.toDouble(), height.toDouble());
    return _sizeFor(width, height, longest);
  });
  try {
    return (image: (await codec.getNextFrame()).image, size: size);
  } finally {
    codec.dispose();
  }
}

/// Which size the file says it has, such as `480 × 360`. Nothing of it is decoded.
Future<String> sidesOf(Uint8List file) async {
  final buffer = await ui.ImmutableBuffer.fromUint8List(file);
  try {
    final about = await ui.ImageDescriptor.encoded(buffer);
    final sides = '${inGroups(about.width)} × ${inGroups(about.height)}';
    about.dispose();
    return sides;
  } finally {
    buffer.dispose();
  }
}

/// A picture out of points that the app itself worked out: red, green, blue and how solid, a byte
/// each. Nothing of it was written by somebody else, so there is no size to doubt.
void paintPhoto(Uint8List points, int width, int height, ValueChanged<ui.Image> then) => ui.decodeImageFromPixels(points, width, height, ui.PixelFormat.rgba8888, then);

/// A picture in its own size as long as there is room, or why it does not show.
class Photo extends StatelessWidget {
  const Photo(this.bytes, {super.key, required this.words});
  final Uint8List bytes;

  /// What a screen reader says.
  final String words;

  @override
  Widget build(BuildContext context) => Image(
    image: _File(bytes), semanticLabel: words, gaplessPlayback: true, filterQuality: FilterQuality.medium,
    errorBuilder: (context, error, _) => Text(error is TooLarge ? '$error' : 'This picture is broken.', style: TextStyle(color: Look.of(context).colours.soft)),
  );
}

/// As `MemoryImage`, and it looks at the sides first.
class _File extends ImageProvider<_File> {
  const _File(this.bytes);
  final Uint8List bytes;

  @override
  Future<_File> obtainKey(ImageConfiguration configuration) => SynchronousFuture(this);

  @override
  ImageStreamCompleter loadImage(_File key, ImageDecoderCallback decode) => MultiFrameImageStreamCompleter(codec: _codec(decode), scale: 1);

  Future<ui.Codec> _codec(ImageDecoderCallback decode) async =>
      decode(await ui.ImmutableBuffer.fromUint8List(bytes), getTargetSize: (width, height) => _sizeFor(width, height, _longest));

  @override
  bool operator ==(Object other) => other is _File && identical(other.bytes, bytes);
  @override
  int get hashCode => identityHashCode(bytes);
}
