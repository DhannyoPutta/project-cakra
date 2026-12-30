// The pictures of results that cards show. Each is fetched again after a new run.

import 'dart:async';
import 'dart:ui' as ui;

import 'package:flutter/foundation.dart';
import 'package:flutter/scheduler.dart';

import '../core/door.dart';
import '../core/server.dart';
import '../parts/photo.dart';
import '../pictures/svg.dart';
import '../pictures/xml.dart';
import '../state.dart' show Step;

typedef _Key = ({String step, String result});
typedef _Asked = ({String version, Server server, Signal signal});

/// The largest side of one that is kept. It is sharp on the widest card at the largest zoom, also on
/// a fine screen, and a huge one does not fill the memory.
const _most = 1200;

class CardPictures extends ChangeNotifier {
  final _asked = <_Key, _Asked>{};
  final _names = <_Key, String>{};
  int _count = 0;

  /// For `Canvas.pictures`, by the names that `nameOf` gives. Another map after each change.
  Map<String, ui.Image> get images => _images;
  Map<String, ui.Image> _images = const {};

  /// What the card calls this one (`cardOf` in `state.dart`), once it is there. A picture that
  /// changed has another name, so that its card is drawn again.
  String? nameOf(String step, String result) => _names[(step: step, result: result)];

  void show(List<Step> steps, Server server) {
    final wanted = {
      for (final step in steps)
        for (final look in step.looks)
          if (look.picture != null) (step: step.name, result: look.result): '${step.standing.ranAt} ${step.old}',
    };
    for (final key in [..._asked.keys]) {
      if (wanted.containsKey(key)) continue;
      _asked.remove(key)!.signal.abort();
      _put(key, null);
    }
    for (final MapEntry(:key, value: version) in wanted.entries) {
      final before = _asked[key];
      if (before != null && before.version == version && before.server.at == server.at && before.server.past == server.past) continue;
      before?.signal.abort();
      final signal = Signal();
      _asked[key] = (version: version, server: server, signal: signal);
      unawaited(_fetch(key, server, signal));
    }
  }

  Future<void> _fetch(_Key key, Server server, Signal signal) async {
    final Uint8List file;
    try {
      file = await server.fetchFile(key.step, key.result, signal: signal);
    } on Object {
      if (signal.isOver) return;
      // The panel says what is wrong with it. The next state is a reason to try again.
      _asked.remove(key);
      return _put(key, null);
    }
    if (signal.isOver) return;
    ui.Image? image;
    try {
      image = await _read(file);
    } on Object {
      // It is none that can be read here, and that does not change until the next run.
    }
    signal.isOver ? image?.dispose() : _put(key, image);
  }

  static Future<ui.Image> _read(Uint8List file) async {
    if (isSvg(file)) {
      final (:drawing, :wrong) = await readSvg(file);
      if (drawing == null) throw Unreadable(wrong!);
      try {
        return await _layered(await drawing.toImage(_most));
      } finally {
        drawing.dispose();
      }
    }
    return (await readPhoto(file, longest: _most)).image;
  }

  /// The same picture, read again. Only what was read has smaller versions of itself on the graphics
  /// card. Without them a small card shows only some of the points, and edges are jagged.
  static Future<ui.Image> _layered(ui.Image drawn) async {
    try {
      final points = await ui.ImmutableBuffer.fromUint8List((await drawn.toByteData())!.buffer.asUint8List());
      final raw = ui.ImageDescriptor.raw(points, width: drawn.width, height: drawn.height, pixelFormat: ui.PixelFormat.rgba8888);
      try {
        final codec = await raw.instantiateCodec();
        try {
          return (await codec.getNextFrame()).image;
        } finally {
          codec.dispose();
        }
      } finally {
        raw.dispose();
        points.dispose();
      }
    } finally {
      drawn.dispose();
    }
  }

  void _put(_Key key, ui.Image? image) {
    final old = _names.remove(key);
    if (old == null && image == null) return;
    final gone = _images[old];
    if (image != null) _names[key] = '${_count += 1}';
    _images = {for (final MapEntry(key: name, value: one) in _images.entries) if (name != old) name: one, if (image != null) _names[key]!: image};
    notifyListeners();
    if (gone != null) _drop([gone]);
  }

  /// The canvas can still draw them until it was built again.
  static void _drop(List<ui.Image> images) => SchedulerBinding.instance.addPostFrameCallback((_) {
    for (final image in images) {
      image.dispose();
    }
  });

  @override
  void dispose() {
    for (final one in _asked.values) {
      one.signal.abort();
    }
    _drop([..._images.values]);
    super.dispose();
  }
}
