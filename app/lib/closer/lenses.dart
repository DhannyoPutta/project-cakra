// Which lens shows a file. A new shape gets its line here.

import 'bytes_lens.dart';
import 'lens.dart';
import 'lines/lines_lens.dart';
import 'picture_lens.dart';

Lens lensOf(OneThing thing) => switch (thing.about.shape) {
  'picture' => PictureLens(thing),
  'lines' => LinesLens(thing),
  // The core can know a shape that this app does not show yet. Bytes can always be shown.
  _ => BytesLens(thing),
};
