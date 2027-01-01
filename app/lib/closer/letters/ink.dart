// How letters and their cells are painted: thousands of them in one frame. The letters are drawn
// once into a small picture, and each one on the stage is a copy of a part of it.

import 'dart:math';
import 'dart:typed_data';
import 'dart:ui' as ui;

import 'package:flutter/painting.dart';

import '../../look/colours.dart';
import '../../look/mixing.dart';
import '../../look/theme.dart';
import '../../look/wear.dart';

/// So wide is a cell at least when its letter shows, and so high a row of them.
const leastCell = 9.0, rowOfLetters = 17.0;

/// The colour of a letter. Orange is none of them, because it means that something differs.
Color colourOf(int letter, Colours colours, {required bool isProtein}) {
  final large = String.fromCharCode(letter & ~32);
  if (isProtein) {
    return 'AFILMVWC'.contains(large) ? colours.seriesBlue : 'KRH'.contains(large) ? colours.seriesTeal : 'DE'.contains(large) ? colours.seriesPurple
        : 'GNPQSTY'.contains(large) ? colours.seriesGrey : colours.track;
  }
  return switch (large) {
    'A' => colours.seriesBlue, 'C' => colours.seriesPurple, 'G' => colours.seriesTeal, 'T' || 'U' => colours.seriesGrey, _ => colours.track,
  };
}

/// Colours of cells and of the letters on them, worked out once for a look.
class Ink {
  Ink(this.look, {required this.isProtein}) {
    final colours = look.colours;
    for (var letter = 0; letter < 128; letter++) {
      final full = colourOf(letter, colours, isProtein: isProtein);
      for (var step = 0; step < steps; step++) {
        final cell = mix(colours.panel, full, _shares[step]);
        _cells[letter * steps + step] = cell.toARGB32();
        _on[letter * steps + step] = _readable(cell).toARGB32();
      }
    }
  }

  final Look look;
  final bool isProtein;

  /// How sure the machine was, in steps: under 10, under 20, under 30, and more.
  static const steps = 4;
  static const _shares = [0.18, 0.4, 0.7, 1.0];
  static int stepOf(int sure) => sure < 10 ? 0 : sure < 20 ? 1 : sure < 30 ? 2 : 3;

  final _cells = Int32List(128 * steps), _on = Int32List(128 * steps);
  int cellOf(int letter, [int step = steps - 1]) => _cells[(letter & 127) * steps + step];
  int onCell(int letter, [int step = steps - 1]) => _on[(letter & 127) * steps + step];

  /// What differs from the reference, and its letter. The machine was not sure of the pale one.
  late final differs = look.colours.seriesOrange.toARGB32(), onDiffers = _readable(look.colours.seriesOrange).toARGB32();
  late final Color _weak = mix(look.colours.panel, look.colours.seriesOrange, 0.4);
  late final weakDiffers = _weak.toARGB32(), onWeakDiffers = _readable(_weak).toARGB32();

  /// A read where it is as the reference.
  late final Color _calmWeak = mix(look.colours.panel, look.colours.seriesCalm, 0.35);
  late final same = look.colours.seriesCalm.toARGB32(), onSame = look.colours.text.toARGB32();
  late final weakSame = _calmWeak.toARGB32(), onWeakSame = look.colours.soft.toARGB32();

  /// Black or white, whichever is easier to read there, or the plain words on something calm.
  Color _readable(Color under) {
    final colours = look.colours;
    if (contrast(under, colours.text) >= 7) return colours.text;
    return contrast(under, colours.onLight) >= contrast(under, colours.onDark) ? colours.onLight : colours.onDark;
  }
}

/// Collects cells and paints them together.
class Cells {
  Cells(this.canvas);
  final ui.Canvas canvas;

  /// More corners than this do not fit into one call.
  static const _most = 16000;
  final _corners = Float32List(_most * 8), _colours = Int32List(_most * 4);
  static final _order = () {
    final order = Uint16List(_most * 6);
    for (var i = 0; i < _most; i++) {
      for (final (j, corner) in const [0, 1, 2, 0, 2, 3].indexed) {
        order[i * 6 + j] = i * 4 + corner;
      }
    }
    return order;
  }();
  int _many = 0;

  void add(double left, double top, double right, double bottom, int colour) {
    if (_many == _most) paint();
    final at = _many * 8;
    _corners[at] = _corners[at + 6] = left;
    _corners[at + 1] = _corners[at + 3] = top;
    _corners[at + 2] = _corners[at + 4] = right;
    _corners[at + 5] = _corners[at + 7] = bottom;
    _colours[_many * 4] = _colours[_many * 4 + 1] = _colours[_many * 4 + 2] = _colours[_many * 4 + 3] = colour;
    _many++;
  }

  void paint() {
    if (_many == 0) return;
    final all = ui.Vertices.raw(
      ui.VertexMode.triangles, Float32List.sublistView(_corners, 0, _many * 8), colors: Int32List.sublistView(_colours, 0, _many * 4),
      indices: Uint16List.sublistView(_order, 0, _many * 6),
    );
    canvas.drawVertices(all, BlendMode.dst, Paint());
    all.dispose();
    _many = 0;
  }
}

/// The letters of the code font in one size, white, so that each copy can have any colour.
class Glyphs {
  Glyphs._(this.ratio) {
    final recorder = ui.PictureRecorder(), canvas = Canvas(recorder)..scale(ratio);
    for (var letter = _first; letter < 127; letter++) {
      final words = TextPainter(
        text: TextSpan(text: String.fromCharCode(letter), style: const TextStyle(
          fontFamily: Fonts.code, fontFamilyFallback: Fonts.otherCode, fontSize: Fonts.small, fontWeight: Fonts.strong, color: Color(0xffffffff), height: 1)),
        textDirection: TextDirection.ltr,
      )..layout();
      words.paint(canvas, Offset((letter - _first) * _wide + (_wide - words.width) / 2, (_high - words.height) / 2));
      words.dispose();
    }
    final picture = recorder.endRecording();
    _all = picture.toImageSync(((127 - _first) * _wide * ratio).ceil(), (_high * ratio).ceil());
    picture.dispose();
  }

  static final _made = <double, Glyphs>{};
  static Glyphs of(double ratio) => _made[ratio] ??= Glyphs._(ratio);

  final double ratio;
  late final ui.Image _all;
  static const _first = 33, _wide = 12.0, _high = 16.0;
}

/// Collects letters and paints them together, over the cells.
class Letters {
  Letters(this.canvas, this.glyphs);
  final ui.Canvas canvas;
  final Glyphs glyphs;
  var _where = Float32List(4 * 4096), _from = Float32List(4 * 4096), _colours = Int32List(4096);
  int _many = 0;

  /// In the middle of this place.
  void add(int letter, double x, double y, int colour) {
    if (letter < Glyphs._first || letter > 126) return;
    if (_many == _colours.length) {
      _where = Float32List(_where.length * 2)..setAll(0, _where);
      _from = Float32List(_from.length * 2)..setAll(0, _from);
      _colours = Int32List(_colours.length * 2)..setAll(0, _colours);
    }
    final at = _many * 4, ratio = glyphs.ratio, left = (letter - Glyphs._first) * Glyphs._wide * ratio;
    _where[at] = 1 / ratio;
    // On whole points of the screen, so that all of them are equally sharp.
    _where[at + 2] = ((x - Glyphs._wide / 2) * ratio).roundToDouble() / ratio;
    _where[at + 3] = ((y - Glyphs._high / 2) * ratio).roundToDouble() / ratio;
    _from[at] = left;
    _from[at + 2] = left + Glyphs._wide * ratio;
    _from[at + 3] = Glyphs._high * ratio;
    _colours[_many++] = colour;
  }

  void paint() {
    if (_many == 0) return;
    canvas.drawRawAtlas(
      glyphs._all, Float32List.sublistView(_where, 0, _many * 4), Float32List.sublistView(_from, 0, _many * 4), Int32List.sublistView(_colours, 0, _many),
      BlendMode.modulate, null, Paint()..filterQuality = FilterQuality.none,
    );
    _many = 0;
  }
}

/// Words on the stage that are laid out once and painted in many frames.
class Printer {
  static const _most = 600;
  final _all = <(String, Color, double, bool), TextPainter>{};

  TextPainter of(Look look, String words, {Color? colour, double size = Fonts.small, bool isStrong = false, double most = double.infinity}) {
    final key = (most.isFinite ? '$words\n${most.round()}' : words, colour ?? look.colours.soft, size, isStrong), known = _all.remove(key);
    if (known != null) return _all[key] = known;
    if (_all.length >= _most) _all.remove(_all.keys.first)!.dispose();
    return _all[key] = TextPainter(
      text: TextSpan(text: words, style: look.words(size: size, colour: key.$2, weight: isStrong ? Fonts.strong : Fonts.plain, line: size + 4)),
      textDirection: TextDirection.ltr, maxLines: 1, ellipsis: '…',
    )..layout(maxWidth: max(1, most));
  }

  void dispose() {
    for (final one in _all.values) {
      one.dispose();
    }
    _all.clear();
  }
}
