// Discs and faces, ready to be turned and drawn. An atom is a disc, and a bond or the line along a
// chain is a row of small ones, so that everything can be sorted by how near it is. Knows nothing
// of widgets.

import 'dart:math';
import 'dart:typed_data';
import 'dart:ui';

import 'solid.dart';
import 'turning.dart';

/// A ball has light and an edge. A plain one has neither, and a rim is a dark one that stands a bit
/// behind its place, so that of many in a row only the two sides show.
enum Kind { plain, ball, rim }

/// Discs that are put together before they are drawn.
class Discs {
  final _at = <double>[], _wide = <double>[], _tone = <int>[], _of = <int>[], _kind = <int>[];
  int get many => _tone.length;

  /// `wide` is from its middle to its edge, in units of the file. `of` is the point that it shows,
  /// and -1 if it shows none.
  void add(double x, double y, double z, double wide, int tone, {int of = -1, Kind kind = Kind.plain}) {
    _at..add(x)..add(y)..add(z);
    _wide.add(wide);
    _tone.add(tone);
    _of.add(of);
    _kind.add(kind.index);
  }

  /// A part of a line, with its dark sides.
  void bead(Place at, double wide, int tone, {int of = -1}) {
    add(at.x, at.y, at.z, wide * 1.18, tone, kind: Kind.rim);
    add(at.x, at.y, at.z, wide, tone, of: of);
  }

  /// From one point to another, in the colour of the first and then of the second. What lies inside
  /// of the two balls there, which are so large, is left out. It has at most so many parts.
  void line(Place from, Place to, double wide, int first, int second, {double after = 0, double before = 0, int most = 400}) {
    final far = to - from, long = far.long, many = (long / (wide * 0.5)).ceil().clamp(1, most);
    for (var i = 0; i <= many; i++) {
      if (i / many * long < after || (1 - i / many) * long < before) continue;
      final at = from + far * (i / many);
      bead(at, wide, 2 * i < many ? first : second);
    }
  }
}

class Drawing {
  /// `least` and `most` are how large a disc is on the screen, whatever the distance. `tones` has a
  /// colour for each face, and `faces` the places of its three corners in `points`.
  Drawing({required Discs discs, Float32List? points, Uint32List? faces, Int32List? tones, this.least = 0.8, this.most = double.infinity, this.keep = 110})
    : at = Float32List.fromList(discs._at), wide = Float32List.fromList(discs._wide), tone = Int32List.fromList(discs._tone), of = Int32List.fromList(discs._of),
      kind = Uint8List.fromList(discs._kind), points = points ?? Float32List(0), corners = faces ?? Uint32List(0), tones = tones ?? Int32List(0) {
    final many = this.tones.length, all = this.points, corners = this.corners;
    normals = Float32List(3 * many);
    for (var face = 0; face < many; face++) {
      final a = 3 * corners[3 * face], b = 3 * corners[3 * face + 1], c = 3 * corners[3 * face + 2];
      final ax = all[b] - all[a], ay = all[b + 1] - all[a + 1], az = all[b + 2] - all[a + 2];
      final bx = all[c] - all[a], by = all[c + 1] - all[a + 1], bz = all[c + 2] - all[a + 2];
      final x = ay * bz - az * by, y = az * bx - ax * bz, z = ax * by - ay * bx, long = sqrt(x * x + y * y + z * z);
      if (long == 0) continue;
      normals[3 * face] = x / long;
      normals[3 * face + 1] = y / long;
      normals[3 * face + 2] = z / long;
    }
  }

  final Float32List at, wide, points;
  final Uint32List corners;
  final Int32List tone, of, tones;
  final Uint8List kind;
  final double least, most;

  /// So much of its colour, of 256, is left of what is far away.
  final int keep;
  late final Float32List normals;

  int get discs => tone.length;
  int get faces => tones.length;

  Place cornerOf(int face, int corner) {
    final from = 3 * corners[3 * face + corner];
    return (x: points[from], y: points[from + 1], z: points[from + 2]);
  }

  // What is worked out again for each frame. The room for it stays.

  late final _order = Uint32List(max(discs, faces)), _depths = Uint16List(max(discs, faces));
  late final _x = Float32List(max(discs, points.length ~/ 3)), _y = Float32List(_x.length), _size = Float32List(discs), _near = Float32List(points.length ~/ 3);
  late final _transforms = Float32List(4 * discs), _rects = Float32List(4 * discs), _inks = Int32List(discs);
  late final _sorted = Float32List(6 * faces), _light = Uint8List(faces), _vertexInks = Int32List(3 * faces);
  final _count = Uint32List(_steps + 1), _kept = Uint16List(_steps + 1);
  static const _steps = 16384;

  /// Draws it as one sees it from there. What is far away is closer to `back`, the colour of the
  /// ground.
  void draw(Canvas canvas, Turning turning, int back) {
    if (faces > 0) _drawFaces(canvas, turning, back);
    if (discs > 0) _drawDiscs(canvas, turning, back);
  }

  /// Puts the first `many` into the order of `_depths`, the smallest first, and leaves out those
  /// with 0.
  int _sort(int many) {
    final count = _count, depths = _depths, order = _order;
    count.fillRange(0, _steps + 1, 0);
    for (var i = 0; i < many; i++) {
      count[depths[i]]++;
    }
    var all = 0;
    for (var step = 1; step <= _steps; step++) {
      final own = count[step];
      count[step] = all;
      all += own;
    }
    for (var i = 0; i < many; i++) {
      final step = depths[i];
      if (step > 0) order[count[step]++] = i;
    }
    return all;
  }

  /// How near something is becomes a step from 1, far away, to `_steps`. They are finer where one is
  /// nearer, as on the screen: it is `from + by / (away - near)`. For each step, `_kept` has how much
  /// of a colour is left there.
  ({double from, double by}) _plan(Turning turning) {
    final Turning(:away, :deep) = turning;
    // Nothing is further away than twice the whole.
    final least = 1 / (away + 2.1 * turning.far), most = 1 / (away - min(turning.nearest, 2.1 * turning.far)), by = (_steps - 1) / (most - least);
    for (var step = 1; step <= _steps; step++) {
      final near = away - 1 / (least + (step - 1) / by), share = ((near + deep) / (2 * deep)).clamp(0.0, 1.0);
      _kept[step] = keep + ((256 - keep) * share).toInt();
    }
    return (from: 1 - least * by, by: by);
  }

  /// Between a colour and the ground: `keep` of 256 is the colour, and `light` of 256 how bright it is.
  @pragma('vm:prefer-inline')
  static int _blend(int tone, int back, int keep, int light) {
    final away = 256 - keep, red = (tone >> 16 & 255) * light >> 8, green = (tone >> 8 & 255) * light >> 8, blue = (tone & 255) * light >> 8;
    return 0xff000000 | (red * keep + (back >> 16 & 255) * away) >> 8 << 16 | (green * keep + (back >> 8 & 255) * away) >> 8 << 8 | (blue * keep + (back & 255) * away) >> 8;
  }

  void _drawDiscs(Canvas canvas, Turning turning, int back) {
    final (:x, :y, :z) = turning.middle;
    final (:from, :by) = _plan(turning);
    final turn = turning.turn, away = turning.away, scale = turning.scale * away, nearest = turning.nearest;
    final t0 = turn[0], t1 = turn[1], t2 = turn[2], t3 = turn[3], t4 = turn[4], t5 = turn[5], t6 = turn[6], t7 = turn[7], t8 = turn[8];
    final width = turning.room.width, height = turning.room.height, halfWidth = width / 2, halfHeight = height / 2, many = discs, ball = Kind.ball.index, rim = Kind.rim.index;
    // As locals, they are read much faster.
    final at = this.at, wide = this.wide, kind = this.kind, tone = this.tone, xs = _x, ys = _y, sizes = _size, depths = _depths, least = this.least, most = this.most;
    for (var i = 0, j = 0; i < many; i++, j += 3) {
      final px = at[j] - x, py = at[j + 1] - y, pz = at[j + 2] - z, near = t6 * px + t7 * py + t8 * pz;
      depths[i] = 0;
      if (near > nearest) continue;
      final part = 1 / (away - near), here = scale * part, sx = halfWidth + (t0 * px + t1 * py + t2 * pz) * here, sy = halfHeight - (t3 * px + t4 * py + t5 * pz) * here;
      var size = wide[i] * here;
      size = size < least ? least : size > most ? most : size;
      if (sx < -size || sy < -size || sx > width + size || sy > height + size) continue;
      xs[i] = sx;
      ys[i] = sy;
      sizes[i] = size;
      final step = (from + by * (kind[i] == rim ? 1 / (away - near + 1.3 * wide[i]) : part)).toInt();
      depths[i] = step < 1 ? 1 : step > _steps ? _steps : step;
    }
    final seen = _sort(many), order = _order, kept = _kept, transforms = _transforms, rects = _rects, inks = _inks;
    for (var to = 0, j = 0; to < seen; to++, j += 4) {
      final i = order[to], size = sizes[i];
      // The picture of the next larger size, so that a small disc is still round.
      var cell = 0, own = _largest;
      while (cell < _sizes - 1 && own >= 2 * size) {
        own *= 0.5;
        cell++;
      }
      // An edge around a tiny disc would be all of it.
      final top = kind[i] == ball && size > 2.5 ? 0.0 : _below, left = _lefts[cell], long = 2 * own + 4, shrunk = size / own;
      transforms[j] = shrunk;
      transforms[j + 1] = 0;
      transforms[j + 2] = xs[i] - shrunk * long * 0.5;
      transforms[j + 3] = ys[i] - shrunk * long * 0.5;
      rects[j] = left;
      rects[j + 1] = top;
      rects[j + 2] = left + long;
      rects[j + 3] = top + long;
      inks[to] = _blend(tone[i], back, kept[depths[i]], kind[i] == rim ? 90 : 256);
    }
    if (seen == 0) return;
    canvas.drawRawAtlas(
      _sprites, Float32List.sublistView(transforms, 0, 4 * seen), Float32List.sublistView(rects, 0, 4 * seen), Int32List.sublistView(inks, 0, seen), BlendMode.modulate,
      Offset.zero & turning.room, Paint()..filterQuality = FilterQuality.low);
  }

  void _drawFaces(Canvas canvas, Turning turning, int back) {
    final (:x, :y, :z) = turning.middle;
    final (:from, :by) = _plan(turning);
    final turn = turning.turn, away = turning.away, scale = turning.scale * away, nearest = turning.nearest;
    final t0 = turn[0], t1 = turn[1], t2 = turn[2], t3 = turn[3], t4 = turn[4], t5 = turn[5], t6 = turn[6], t7 = turn[7], t8 = turn[8];
    final width = turning.room.width, height = turning.room.height, halfWidth = width / 2, halfHeight = height / 2, many = faces;
    final points = this.points, corners = this.corners, normals = this.normals, tones = this.tones, xs = _x, ys = _y, nears = _near, depths = _depths, lights = _light;
    for (var i = 0, j = 0; i < nears.length; i++, j += 3) {
      final px = points[j] - x, py = points[j + 1] - y, pz = points[j + 2] - z, near = t6 * px + t7 * py + t8 * pz, here = scale / (away - near);
      nears[i] = near;
      xs[i] = halfWidth + (t0 * px + t1 * py + t2 * pz) * here;
      ys[i] = halfHeight - (t3 * px + t4 * py + t5 * pz) * here;
    }
    // From above and a little from the left, and the same on both sides of a face, because many
    // files turn some of them the wrong way.
    final lx = t0 * -0.3 + t3 * 0.42 + t6 * 0.86, ly = t1 * -0.3 + t4 * 0.42 + t7 * 0.86, lz = t2 * -0.3 + t5 * 0.42 + t8 * 0.86;
    for (var face = 0, j = 0; face < many; face++, j += 3) {
      final a = corners[j], b = corners[j + 1], c = corners[j + 2], na = nears[a], nb = nears[b], nc = nears[c];
      depths[face] = 0;
      if (na > nearest || nb > nearest || nc > nearest) continue;
      final ax = xs[a], bx = xs[b], cx = xs[c], ay = ys[a], by_ = ys[b], cy = ys[c];
      if (ax < 0 && bx < 0 && cx < 0 || ay < 0 && by_ < 0 && cy < 0 || ax > width && bx > width && cx > width || ay > height && by_ > height && cy > height) continue;
      final step = (from + by / (away - (na + nb + nc) / 3)).toInt();
      depths[face] = step < 1 ? 1 : step > _steps ? _steps : step;
      final light = normals[j] * lx + normals[j + 1] * ly + normals[j + 2] * lz;
      lights[face] = 100 + (155 * (light < 0 ? -light : light)).toInt();
    }
    final seen = _sort(many), order = _order, kept = _kept, sorted = _sorted, inks = _vertexInks;
    for (var to = 0, j = 0, k = 0; to < seen; to++, j += 6, k += 3) {
      final face = order[to], a = corners[3 * face], b = corners[3 * face + 1], c = corners[3 * face + 2];
      sorted[j] = xs[a];
      sorted[j + 1] = ys[a];
      sorted[j + 2] = xs[b];
      sorted[j + 3] = ys[b];
      sorted[j + 4] = xs[c];
      sorted[j + 5] = ys[c];
      final ink = _blend(tones[face], back, kept[depths[face]], lights[face]);
      inks[k] = ink;
      inks[k + 1] = ink;
      inks[k + 2] = ink;
    }
    if (seen == 0) return;
    final vertices = Vertices.raw(VertexMode.triangles, Float32List.sublistView(sorted, 0, 6 * seen), colors: Int32List.sublistView(inks, 0, 3 * seen));
    canvas.drawVertices(vertices, BlendMode.dst, Paint());
    vertices.dispose();
  }

  /// The disc that one sees there, or the nearest one beside it, as its place in `of`.
  int? discAt(Turning turning, Offset pointer, {double beside = 8}) {
    int? found;
    var depth = double.negativeInfinity, away = beside, isHit = false;
    for (var i = 0; i < discs; i++) {
      if (of[i] < 0) continue;
      final seen = turning.see((x: at[3 * i], y: at[3 * i + 1], z: at[3 * i + 2]));
      if (seen == null) continue;
      final far = (seen.at - pointer).distance, size = (wide[i] * seen.scale).clamp(least, most);
      if (far <= size) {
        if (isHit && seen.depth <= depth) continue;
        (isHit, depth, found) = (true, seen.depth, i);
      } else if (!isHit && far < away) {
        (away, found) = (far, i);
      }
    }
    return found;
  }

  /// The face that one sees there, where on it, and how near that is.
  ({int face, double depth})? faceAt(Turning turning, Offset pointer) {
    ({int face, double depth})? found;
    // Most corners belong to several faces.
    final seen = [for (var i = 0; i + 2 < points.length; i += 3) turning.see((x: points[i], y: points[i + 1], z: points[i + 2]))];
    for (var face = 0; face < faces; face++) {
      final a = seen[corners[3 * face]], b = seen[corners[3 * face + 1]], c = seen[corners[3 * face + 2]];
      if (a == null || b == null || c == null) continue;
      double side(Offset from, Offset to, Offset at) => (to.dx - from.dx) * (at.dy - from.dy) - (to.dy - from.dy) * (at.dx - from.dx);
      final whole = side(a.at, b.at, c.at);
      if (whole == 0) continue;
      final u = side(b.at, c.at, pointer) / whole, v = side(c.at, a.at, pointer) / whole, w = 1 - u - v;
      if (u < 0 || v < 0 || w < 0) continue;
      final depth = u * a.depth + v * b.depth + w * c.depth;
      if (found == null || depth > found.depth) found = (face: face, depth: depth);
    }
    return found;
  }

  // Pictures of a disc in several sizes, in white. The colour is multiplied with them.

  static const _sizes = 6, _largest = 64.0;

  /// The row without an edge is below the other one. Each picture has two free points around it.
  static const _below = 2 * _largest + 4;
  static final _lefts = Float64List.fromList([for (var cell = 0; cell < _sizes; cell++) 4 * _largest * (1 - 1 / (1 << cell)) + 4 * cell]);

  static final Image _sprites = _paint();
  static Image _paint() {
    final recorder = PictureRecorder(), canvas = Canvas(recorder);
    const white = Color(0xffffffff), dark = Color(0xff4c4c4c);
    for (var cell = 0; cell < _sizes; cell++) {
      final size = _largest / (1 << cell), middle = Offset(_lefts[cell] + size + 2, size + 2);
      canvas
        ..drawCircle(middle, size, Paint()..color = dark)
        ..drawCircle(middle, size * 0.9, Paint()..shader = Gradient.radial(middle - Offset(size * 0.3, size * 0.35), size * 1.5, const [white, Color(0xffc2c2c2)]))
        ..drawCircle(middle + const Offset(0, _below), size, Paint()..color = white);
    }
    final picture = recorder.endRecording(), image = picture.toImageSync((_lefts.last + 2 * _largest).ceil(), (2 * _below).ceil());
    picture.dispose();
    return image;
  }
}

/// Cuts faces with long edges into smaller ones, because those are sorted by how near their middle
/// is. An edge is always cut in its middle, so two faces beside each other still fit. Also gives
/// from which face each one comes.
({Float32List points, Uint32List faces, List<int> from}) cutFaces(Float32List points, Uint32List faces, double longest, {int most = 120000}) {
  for (var longer = longest; ; longer *= 1.5) {
    final all = [...points], own = <int>[], from = <int>[], middles = <(int, int), int>{};
    double long(int a, int b) => sqrt(pow(all[3 * a] - all[3 * b], 2) + pow(all[3 * a + 1] - all[3 * b + 1], 2) + pow(all[3 * a + 2] - all[3 * b + 2], 2));
    int middleOf(int a, int b) => middles[a < b ? (a, b) : (b, a)] ??= () {
      for (var i = 0; i < 3; i++) {
        all.add((all[3 * a + i] + all[3 * b + i]) / 2);
      }
      return all.length ~/ 3 - 1;
    }();
    for (var face = 0; face < faces.length ~/ 3 && from.length <= most; face++) {
      final open = [(faces[3 * face], faces[3 * face + 1], faces[3 * face + 2])];
      while (open.isNotEmpty && from.length <= most) {
        final (a, b, c) = open.removeLast();
        final ab = long(a, b), bc = long(b, c), ca = long(c, a), widest = max(ab, max(bc, ca));
        if (!(widest > longer)) {
          own..add(a)..add(b)..add(c);
          from.add(face);
          continue;
        }
        final (one, other, last) = widest == ab ? (a, b, c) : widest == bc ? (b, c, a) : (c, a, b);
        final middle = middleOf(one, other);
        open..add((one, middle, last))..add((middle, other, last));
      }
    }
    if (from.length <= most) return (points: Float32List.fromList(all), faces: Uint32List.fromList(own), from: from);
  }
}
