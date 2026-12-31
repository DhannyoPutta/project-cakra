// The small pictures of a wall. Only those that show are read, a few at a time, the nearest to the
// top first. Each is made small as it is read, so the memory never has a large one for long.

import 'dart:async';
import 'dart:collection';
import 'dart:ui' as ui;

import 'package:flutter/foundation.dart';

import '../../core/door.dart';
import '../../parts/photo.dart';

/// So long is the longer side of what is kept, for tiles up to about two thirds of that.
const _sizes = [48, 144, 480];

/// A picture that shows has one of these sizes, and more is read when somebody comes closer.
int sizeFor(double pixels) => _sizes.firstWhere((size) => size >= pixels * 1.4, orElse: () => _sizes.last);

class Thumbs extends ChangeNotifier {
  Thumbs(this._read, {this.most = 256 * 1024 * 1024});

  /// The bytes of a file.
  final Future<Uint8List> Function(int thing, Signal signal) _read;

  /// So many bytes of memory they may have together.
  final int most;

  /// So many are read at the same time.
  static const _together = 8;

  /// What was used last is at the end.
  final _kept = LinkedHashMap<(int, int), ui.Image>();
  final _broken = <int>{};
  final _reading = <(int, int), Signal>{};
  var _wanted = <(int, int)>[];
  int _bytes = 0;
  bool _isGone = false;

  int get bytes => _bytes;

  /// It is no picture, or cannot be read.
  bool isBroken(int thing) => _broken.contains(thing);

  /// The one in this size, or the best one that is there until then.
  ui.Image? of(int thing, int size) {
    final own = _kept.remove((thing, size));
    if (own != null) return _kept[(thing, size)] = own;
    for (final other in _sizes.reversed) {
      if (_kept[(thing, other)] case final image?) return image;
    }
    return null;
  }

  /// What shows now, with the most important ones first. What nobody sees any more is not read.
  void want(Iterable<int> things, int size) {
    _wanted = [for (final thing in things) if (!_kept.containsKey((thing, size)) && !_broken.contains(thing)) (thing, size)];
    final set = _wanted.toSet();
    for (final MapEntry(:key, :value) in [..._reading.entries]) {
      if (!set.contains(key)) value.abort();
    }
    _go();
  }

  void _go() {
    while (!_isGone && _reading.length < _together) {
      final next = _wanted.indexWhere((one) => !_reading.containsKey(one));
      if (next < 0) return;
      unawaited(_load(_wanted.removeAt(next)));
    }
  }

  Future<void> _load((int, int) key) async {
    final (thing, size) = key;
    final signal = _reading[key] = Signal();
    try {
      final file = await _read(thing, signal);
      if (!signal.isOver) {
        final (:image, size: _) = await readPhoto(file, longest: size);
        _isGone ? image.dispose() : _keep(key, image);
      }
    } on Aborted {
      // Somebody moved on.
    } on Object {
      if (!signal.isOver) _broken.add(thing);
    }
    _reading.remove(key);
    if (_isGone) return;
    notifyListeners();
    _go();
  }

  void _keep((int, int) key, ui.Image image) {
    if (_kept.remove(key) case final old?) _drop(old);
    _kept[key] = image;
    _bytes += _bytesOf(image);
    while (_bytes > most && _kept.length > 1) {
      _drop(_kept.remove(_kept.keys.first)!);
    }
  }

  static int _bytesOf(ui.Image image) => image.width * image.height * 4;

  void _drop(ui.Image image) {
    _bytes -= _bytesOf(image);
    image.dispose();
  }

  @override
  void dispose() {
    _isGone = true;
    for (final signal in _reading.values) {
      signal.abort();
    }
    for (final image in _kept.values) {
      image.dispose();
    }
    _kept.clear();
    super.dispose();
  }
}
