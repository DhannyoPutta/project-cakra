// The program beside the app that shows a page which a step made (`app/viewer`). It has no right to
// the network or to files, so a page of a stranger cannot take anything out.

import 'dart:async';
import 'dart:convert';
import 'dart:io';
import 'dart:typed_data';

/// Where a page is, in points of the screen from the corner of the window. `frame` is the part of it that shows.
typedef Place = ({int left, int top, int right, int bottom});
typedef Placed = ({Place frame, Place page, int zoom});

/// Shows one page and ends with it.
abstract interface class Viewer {
  /// One word or two for each thing that happens: `shown`, `focus`, `lost`, `leave forward`, `leave back`,
  /// `leave escape`, `problem …`. It ends when the program does.
  Stream<String> get said;
  void place(Placed placed);

  /// Hidden, it keeps the page.
  void show(bool isShown);

  /// `forward` or `back` gives the page the keyboard, `app` takes it away.
  void focus(String to);
  void close();
}

String _program() => '${File(Platform.resolvedExecutable).parent.path}${Platform.pathSeparator}viewer.exe';

/// Only Windows has it so far.
Viewer? openViewer(Uint8List page) => Platform.isWindows ? _Program(page) : null;

/// Takes away what is left of pages if the app was ended by force. For the start of the app.
Future<void> clearOldPages() async {
  if (!Platform.isWindows) return;
  try {
    await Process.run(_program(), ['clear']);
  } on ProcessException {
    // Then there are no pages either.
  }
}

class _Program implements Viewer {
  _Program(Uint8List page) {
    unawaited(_start(page));
  }

  final _said = StreamController<String>();
  Process? _process;
  final _early = <String>[];
  bool _isClosed = false;

  @override
  Stream<String> get said => _said.stream;

  Future<void> _start(Uint8List page) async {
    try {
      final process = await Process.start(_program(), ['show', '$pid']);
      unawaited(process.stderr.drain<void>());
      // When it ends first, what is written to it fails. Its end says enough.
      unawaited(process.stdin.done.catchError((_) {}));
      process.stdin
        ..add((ByteData(8)..setUint64(0, page.length, Endian.little)).buffer.asUint8List())
        ..add(page);
      _process = process;
      _early
        ..forEach(_ask)
        ..clear();
      if (_isClosed) unawaited(process.stdin.close().catchError((_) {}));
      await for (final line in process.stdout.transform(const Utf8Decoder(allowMalformed: true)).transform(const LineSplitter())) {
        if (!_isClosed) _said.add(line);
      }
    } on ProcessException {
      if (!_isClosed) _said.add('problem program');
    }
    await _said.close();
  }

  void _ask(String line) {
    if (_process case final process?) {
      process.stdin.writeln(line);
    } else {
      _early.add(line);
    }
  }

  @override
  void place(Placed placed) {
    String four(Place at) => '${at.left} ${at.top} ${at.right} ${at.bottom}';
    if (!_isClosed) _ask('place ${four(placed.frame)} ${four(placed.page)} ${placed.zoom}');
  }

  @override
  void show(bool isShown) => _isClosed ? null : _ask('show ${isShown ? 'yes' : 'no'}');

  @override
  void focus(String to) => _isClosed ? null : _ask('focus $to');

  /// It ends by itself when nobody talks to it any more, also after a crash of the app.
  @override
  void close() {
    if (_isClosed) return;
    _isClosed = true;
    if (_process case final process?) unawaited(process.stdin.close().catchError((_) {}));
  }
}
