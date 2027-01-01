// Which lens shows a file. A new shape gets its line here.

import 'bytes_lens.dart';
import 'lens.dart';
import 'letters/letters_lens.dart';
import 'lines/lines_lens.dart';
import 'picture_lens.dart';
import 'strip/strip_lens.dart';
import 'tree/tree_lens.dart';
import 'plane/plane_lens.dart';
import 'space/space_lens.dart';

Lens lensOf(OneThing thing) => switch (thing.about.shape) {
  'letters' => LettersLens(thing),
  'picture' => PictureLens(thing),
  'strip' => StripLens(thing),
  'lines' => LinesLens(thing),
  'tree' => TreeLens(thing),
  'plane' => PlaneLens(thing),
  'space' => SpaceLens(thing),
  // The core can know a shape that this app does not show yet. Bytes can always be shown.
  _ => BytesLens(thing),
};
