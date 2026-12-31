// How a card with a chart is copied and saved: as a picture, just as it shows.

import 'dart:async';

import '../core/door.dart';
import '../parts/saving/save.dart';
import '../system/system.dart';
import '../views/card_parts.dart';
import 'give_buttons.dart';
import 'giving.dart';
import 'of_step.dart' show copiedAt;

/// `title` is what a file with it is called, and `about` which card it is.
Give giveCard(CardNow card, {required Object what, required String title, required String about}) => Give(
  what: what, kind: 'the chart', about: about,
  onCopy: (giving) => giving.copy(() async {
    await system.copyPicture(await card.picture(at: copiedAt) ?? (throw _none));
    return [plain('Copied the picture.')];
  }),
  onSave: (giving) => giving.save(what, '${nameOf(title)}.png', (_, _) async => Stream.value(await card.picture() ?? (throw _none))),
);

const _none = Refusal('no_picture', 'There is no picture of it now');
