// Writes a file where the user wants it. It gets its name only when all of it is there: a break, a full
// disk or a second thought leaves no half file, and what was there before stays until then.

import 'dart:async';
import 'dart:io';
import 'dart:math';

import '../core/door.dart';

/// Ends the name of a file that is not whole yet.
const partEnding = '.part';

/// Takes the bytes as fast as the disk does, so that a large file never fills the memory. A link with this
/// name gives way to the file, because the dialog does not say where it leads.
Future<void> writeWhole(String path, Stream<List<int>> bytes) async {
  // Beside it, because only there a file gets another name in one go.
  final part = File('${File(path).parent.path}${Platform.pathSeparator}.cakrawala-${Random.secure().nextInt(1 << 32).toRadixString(16)}$partEnding');
  var isOurs = false;
  try {
    await part.create(exclusive: true);
    isOurs = true;
    final out = await part.open(mode: FileMode.writeOnly);
    try {
      // The next piece is asked for when this one is on the disk.
      await for (final piece in bytes) {
        await out.writeFrom(piece);
      }
      await out.flush();
    } finally {
      await out.close();
    }
    await part.rename(path);
    isOurs = false;
  } on FileSystemException catch (error) {
    throw Refusal('not_saved', 'It could not be saved: ${error.osError?.message ?? error.message}');
  } on Refusal {
    rethrow;
  } on IOException {
    throw const Refusal('broke_off', 'It broke off before all of it was there, so nothing was saved');
  } finally {
    if (isOurs) await part.delete().then<void>((_) {}, onError: (_) {});
  }
}
