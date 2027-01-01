// Where the sides stand while somebody looks closer. It is not kept: the cards have their own.

import '../panel/areas.dart';

/// Narrower than with the cards, because the data needs the room. Each has only as many tabs as fit in
/// one line, and the others wait beside the cards.
Part lookingAreas({required bool hasTerminal}) => Part.split('row', [
  Part.tabs(const ['Groups', 'History']),
  Part.split('column', [Part.cards(), Part.tabs([ofLooking[1], 'Scratchpad', if (hasTerminal) 'Terminal'])], const [596, 132]),
  Part.tabs([ofLooking[2], 'Code', 'Setup']),
], const [232, 860, 300]);
