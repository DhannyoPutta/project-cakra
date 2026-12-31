// How each kind of result is copied and saved.

import 'dart:async';
import 'dart:convert';
import 'dart:math';
import 'dart:typed_data';
import 'dart:ui' as ui;

import 'package:flutter/services.dart';

import '../core/door.dart';
import '../core/server.dart';
import '../panel/sift.dart';
import '../panel/sifter.dart';
import '../parts/photo.dart';
import '../pictures/svg.dart';
import '../pictures/xml.dart' show isSvg;
import '../state.dart';
import '../system/system.dart';
import 'give_buttons.dart';
import 'giving.dart';

/// The longer side of a picture that is copied. The program that it is pasted in keeps all of its points in
/// memory, and so does the clipboard.
const longestCopied = 4096;

/// How many points of a copied drawing or chart are one of the app.
const copiedAt = 2.0;

/// So much of a text is copied, in bytes. No program likes to paste more.
const mostText = 8 * 1024 * 1024;

/// A step with one result does not have to say how that is called.
const _unnamed = 'output';

/// What a file with a result is called: `chart-picture.png`. Data is called like its own file.
String fileOf(Step step, String result, String ending) {
  final own = step.kind == 'data' ? (step.file ?? '').split(RegExp(r'[\\/]')).last.replaceFirst(RegExp(r'\.[^.]*$'), '') : '';
  final name = own.isNotEmpty ? own : result == _unnamed ? step.name : '${step.name}-$result';
  return ending.isEmpty ? name : '$name.$ending';
}

/// Everything but a table. Nothing for a folder, and nothing for data: the core gives only files that a step made.
Give? giveOf(Server server, Step step, Result result) {
  final Result(:name, :type, :shows) = result;
  if (shows == 'nothing' || step.kind == 'data') return null;
  final isValue = type == 'value' || type == 'choice';
  final kind = switch (shows) { 'picture' => 'the picture', 'page' => 'the page', 'text' => isValue ? 'the value' : 'the text', _ => 'the file' };
  return Give(
    what: (server.past, step.name, name), kind: kind, about: '$name of ${step.name}',
    onCopy: switch (shows) {
      'picture' => (giving) => giving.copy(() async => _copyPicture(await server.fetchFile(step.name, name))),
      'text' => (giving) => giving.copy(() => _copyText(server, step.name, name, isValue: isValue)),
      _ => null,
    },
    onSave: (giving) => giving.save(
      (server.past, step.name, name), fileOf(step, name, isValue ? 'txt' : type == 'file' ? '' : type), (signal, _) => server.openFile(step.name, name, signal: signal),
    ),
  );
}

Future<Outcome> _copyPicture(Uint8List bytes) async {
  if (isSvg(bytes)) {
    final (:drawing, :wrong) = await readSvg(bytes);
    if (drawing == null) throw Refusal('no_picture', 'This drawing cannot be copied: ${wrong ?? 'nobody knows why'}');
    try {
      await system.copyPicture(await _pngOfDrawing(drawing));
    } finally {
      drawing.dispose();
    }
    return [plain('Copied the picture.')];
  }
  final ({ui.Image image, ui.Size size}) read;
  try {
    read = await readPhoto(bytes, longest: longestCopied);
  } on TooLarge catch (error) {
    throw Refusal('too_large', '$error Download it instead');
  } on Object {
    throw const Refusal('no_picture', 'This picture is broken');
  }
  final (:image, :size) = read;
  try {
    // Written anew, so that nothing else that the file has goes along.
    await system.copyPicture(await pngOf(image));
    final isSmaller = image.width < size.width;
    return [plain(isSmaller ? 'Copied the picture in a smaller size: ${inGroups(image.width)} x ${inGroups(image.height)}.' : 'Copied the picture.')];
  } finally {
    image.dispose();
  }
}

Future<Uint8List> pngOf(ui.Image image) async {
  final bytes = await image.toByteData(format: ui.ImageByteFormat.png);
  if (bytes == null) throw const Refusal('no_picture', 'It could not be made into a picture');
  return bytes.buffer.asUint8List(bytes.offsetInBytes, bytes.lengthInBytes);
}

Future<Uint8List> _pngOfDrawing(Drawing drawing) async {
  final own = drawing.size, scale = min(copiedAt, longestCopied / own.longestSide), size = own * scale;
  final recorder = ui.PictureRecorder();
  drawing.paint(ui.Canvas(recorder), size);
  final drawn = recorder.endRecording(), image = await drawn.toImage(max(1, size.width.round()), max(1, size.height.round()));
  try {
    return await pngOf(image);
  } finally {
    drawn.dispose();
    image.dispose();
  }
}

/// What a terminal would obey, and what no program shows.
final _unseen = RegExp('\x1b\\[[0-?]*[ -/]*[@-~]|\x1b\\][^\x07\x1b]*(\x07|\x1b\\\\)|[\x00-\x08\x0b\x0c\x0e-\x1f\x7f-\x9f]');

Future<Outcome> _copyText(Server server, String step, String result, {required bool isValue}) async {
  final signal = Signal(), all = BytesBuilder(copy: false);
  var hasMore = false;
  await for (final piece in await server.openFile(step, result, signal: signal)) {
    if (all.length + piece.length > mostText) {
      all.add(Uint8List.sublistView(Uint8List.fromList(piece), 0, mostText - all.length));
      hasMore = true;
      break;
    }
    all.add(piece);
  }
  signal.abort();
  final bytes = all.takeBytes();
  if (bytes.contains(0)) throw const Refusal('not_text', 'This result is not text. Download it instead');
  // A letter can be cut in two at the end.
  final text = utf8.decode(bytes, allowMalformed: true).replaceAll(_unseen, '');
  await Clipboard.setData(ClipboardData(text: isValue ? text.trimRight() : text));
  return [plain(hasMore ? 'Copied the first ${mostText ~/ (1024 * 1024)} MB of the text. Download it for all of it.' : isValue ? 'Copied the value.' : 'Copied the text.')];
}

/// A table with the order and the filters that show.
Give giveTable(Server server, Step step, String result, Sifter sifter) {
  final what = (server.past, step.name, result), title = tableTitle(step, result).name;
  Json about({required bool knows}) => {'result': result, 'sift': questionOf(sifter.shown), 'knows': knows};

  Future<Outcome> copy(Giving giving, {required bool knows}) async {
    final said = await server.copyTable(step.name, about(knows: knows));
    if (said['asks'] case final Json asks) {
      sifter.askFirst(HeavyRead(asks), (words: 'Copying', column: null, button: 'Copy'), () => giving.copy(() => copy(giving, knows: true)));
      return null;
    }
    await Clipboard.setData(ClipboardData(text: (said['text'] as String).replaceAll(_unseen, '')));
    return [plain(copiedWords(said['rows'] as int, hasMore: said['has_more'] as bool, of: _manyIn(sifter)))];
  }

  Bytes bytes(Giving giving, {required bool knows}) => (signal, path) async {
    final (:asks, :file) = await server.saveTable(step.name, about(knows: knows), signal: signal);
    if (file != null) return _marked(file);
    sifter.askFirst(HeavyRead(asks!), (words: 'Saving', column: null, button: 'Save'), () => giving.write(what, path, bytes(giving, knows: true)));
    return null;
  };

  return Give(
    what: what, kind: 'the table', about: title,
    onCopy: (giving) => giving.copy(() => copy(giving, knows: sifter.knows)),
    onSave: (giving) => giving.save(what, fileOf(step, result, 'csv'), bytes(giving, knows: sifter.knows)),
  );
}

/// How many rows there are with these filters, if somebody counted.
int? _manyIn(Sifter sifter) => sifter.shown.isPart ? sifter.table?.fits : sifter.table?.allRows;

String copiedWords(int rows, {required bool hasMore, int? of}) => !hasMore
    ? 'Copied ${count(rows, 'row')}.'
    : of != null ? 'Copied the first ${inGroups(rows)} of ${count(of, 'row')}. Download it for all of them.' : 'Copied the first ${count(rows, 'row')}. There are more: download it for all of them.';

/// With a mark at the beginning. Without it, some programs read other letters than there are.
Stream<List<int>> _marked(Stream<List<int>> file) async* {
  yield const [0xef, 0xbb, 0xbf];
  yield* file;
}
