// Where cards are when the user moved some of them by hand. Such a card keeps its distance to
// a neighbour, and all others follow the wires. So a new step gets its place in the row, and
// what was placed by hand moves along. Knows nothing of widgets.

import 'dart:ui';

import '../core/door.dart' show Json;
import 'cards.dart';
import 'grid.dart';

/// How far a card is from its neighbour, in squares: `across` from edge to edge, and `down` from
/// top to top. It is to the right of `after`, or to the left of `before`. Without a neighbour, it is
/// how far it is from where it would be by itself.
typedef Place = ({String? after, String? before, double across, double down});

Place placeIn(Json said) => (
  after: said['after'], before: said['before'], across: ((said['by'] as List)[0] as num).toDouble(), down: ((said['by'] as List)[1] as num).toDouble(),
);
Json saidOf(Place place) => {'after': place.after, 'before': place.before, 'by': [_plain(place.across), _plain(place.down)]};

/// A whole number without a point, as the core writes it.
num _plain(double value) => value == value.roundToDouble() ? value.toInt() : value;

typedef Saved = Map<String, Place>;

/// Nothing for a card means that it follows the wires again.
typedef Changes = Map<String, Place?>;

/// `tidied` is where all cards would be by themselves, and `places` where they are.
typedef Layout = ({Map<String, Card> cards, List<Wire> wires, Map<String, Offset> tidied, Saved saved, Map<String, Offset> places});

typedef _Neighbour = ({String name, bool isBefore});

_Neighbour? _neighbourIn(Place place) => switch (place) {
  (:final after?, before: _, across: _, down: _) => (name: after, isBefore: false),
  (after: null, :final before?, across: _, down: _) => (name: before, isBefore: true),
  _ => null,
};

Layout layoutOf(List<Card> cards, List<Wire> wires, Map<String, Offset> tidied, Saved saved) {
  final byName = {for (final card in cards) card.name: card};
  final places = <String, Offset>{};
  final taken = <Rect>[];
  Offset put(Card card, Offset wanted) {
    // Another card may have grown, or be new. The one that was placed by hand gives way.
    final at = nearestPlace(wanted & card.size, taken, isSnapping: false);
    taken.add(at & card.size);
    return places[card.name] = at;
  }

  for (final card in cards) {
    if (!saved.containsKey(card.name)) put(card, tidied[card.name]!);
  }
  Offset find(Card card, Set<String> above) {
    final known = places[card.name];
    if (known != null) return known;
    final place = saved[card.name]!, own = tidied[card.name]!, next = _neighbourIn(place);
    if (next == null) return put(card, own + Offset(place.across, place.down) * square);
    final path = {...above, card.name}, other = byName[next.name];
    // Two cards can each be next to the other, after two people moved them.
    if (other == null || path.contains(next.name)) return put(card, own);
    final start = _startOf(next, find(other, path), other, card);
    return put(card, start + Offset(next.isBefore ? -place.across : place.across, place.down) * square);
  }

  for (final card in cards) {
    find(card, const {});
  }
  return (cards: byName, wires: wires, tidied: tidied, saved: saved, places: places);
}

/// Where a card touches its neighbour, level with it.
Offset _startOf(_Neighbour next, Offset at, Card other, Card card) => at.translate(next.isBefore ? -card.size.width : other.size.width, 0);

Layout _with(Layout layout, Map<String, Offset> places) =>
    (cards: layout.cards, wires: layout.wires, tidied: layout.tidied, saved: layout.saved, places: places);

/// What to save when a card goes to a place. Only this card moves.
Changes placing(Layout layout, String name, Offset at) {
  final next = _with(layout, {...layout.places, name: at});
  return {
    name: layout.tidied[name] == at ? null : _describe(next, name, _neighbourOf(layout, name)),
    // Those that were placed next to it stay where they are.
    for (final MapEntry(key: other, value: place) in layout.saved.entries)
      if (other != name && _neighbourIn(place)?.name == name && next.places.containsKey(other)) other: _describe(next, other, _neighbourIn(place)),
  };
}

/// As JavaScript rounds, where a half goes up. Never a zero with a minus.
double _round(double value) => (value + 0.5).floorToDouble() + 0.0;

/// What to save for a new card that is fed by another one. Its first connection point, which is so
/// `low` on it, comes to this point.
Place beside(Layout layout, String from, Offset at, {required bool isSnapping, double? low}) {
  final place = layout.places[from]!;
  double squares(double pixels) => isSnapping ? _round(pixels / square) : _round(100 * pixels / square) / 100;
  return (
    after: from, before: null, across: squares(at.dx - place.dx - layout.cards[from]!.size.width), down: squares(at.dy - (low ?? heightOf(0)) - place.dy),
  );
}

/// What to save so that every card stands on the grid again.
Changes snapping(Layout layout) {
  if (isOnGrid(layout.saved)) return const {};
  final places = {...layout.places};
  Rect box(String name) => places[name]! & layout.cards[name]!.size;
  final names = [for (final name in layout.saved.keys) if (places.containsKey(name)) name];
  for (final name in names) {
    places[name] = freePlace(box(name), [for (final other in places.keys) if (other != name) box(other)]);
  }
  final next = _with(layout, places);
  _Neighbour? besideOf(String name) {
    final beside = _neighbourIn(layout.saved[name]!);
    return beside == null || layout.cards.containsKey(beside.name) ? beside : _neighbourOf(layout, name);
  }

  return {for (final name in names) name: _describe(next, name, besideOf(name))};
}

/// Whether nobody placed a card between the lines.
bool isOnGrid(Saved saved) => saved.values.every((place) => place.across == place.across.roundToDouble() && place.down == place.down.roundToDouble());

Place _describe(Layout layout, String name, _Neighbour? next) {
  final (:cards, :places, :tidied, wires: _, saved: _) = layout;
  final start = next == null ? tidied[name]! : _startOf(next, places[next.name]!, cards[next.name]!, cards[name]!);
  final far = places[name]! - start;
  double squares(double pixels) => _round(100 * pixels / square) / 100;
  final across = squares(far.dx), isBefore = next?.isBefore ?? false;
  return (after: isBefore ? null : next?.name, before: isBefore ? next!.name : null, across: isBefore ? 0 - across + 0.0 : across, down: squares(far.dy));
}

/// The first card that feeds this one, or else the first one that it feeds.
_Neighbour? _neighbourOf(Layout layout, String name) {
  final (:cards, :wires, :saved, tidied: _, places: _) = layout;
  // One that is placed next to this card itself says nothing.
  bool leadsBack(String start) {
    final seen = <String>{};
    for (String? at = start; at != null && seen.add(at);) {
      if (at == name) return true;
      final place = saved[at];
      at = place == null ? null : _neighbourIn(place)?.name;
    }
    return false;
  }

  // No step follows a chart, which can go at any time.
  return [
    for (final wire in wires) if (wire.to == name) (name: wire.from, isBefore: false),
    for (final wire in wires) if (wire.from == name) (name: wire.to, isBefore: true),
  ].where((one) => cards.containsKey(one.name) && cards[one.name]!.chart == null && !leadsBack(one.name)).firstOrNull;
}
