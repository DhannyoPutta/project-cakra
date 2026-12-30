// Where the cards are, and what the user did about it. A card moves at once, and the core is told
// afterwards. It keeps the places in small files of the project.

import 'dart:ui';

import 'package:flutter/foundation.dart';

import 'canvas/cards.dart';
import 'canvas/layout.dart' hide beside;
import 'canvas/layout.dart' as layouts show beside;
import 'canvas/room.dart';
import 'canvas/tidy.dart' as tidying show tidy;
import 'core/door.dart';
import 'core/server.dart';
import 'state.dart' show Project;

Saved _savedIn(Project state) => {for (final MapEntry(:key, :value) in state.places.entries) key: placeIn(value as Json)};

/// Where the cards are that nobody can move, such as those of an earlier run.
Map<String, Offset> placesOf(Project state, List<Card> cards, List<Wire> wires) {
  final flat = [for (final card in cards) folded(card)];
  return roomFor(cards, layoutOf(flat, wires, tidying.tidy(flat, wires), _savedIn(state)).places);
}

class Placing extends ChangeNotifier {
  Placing(this._server);
  final Server _server;

  List<Card> _cards = const [], _flat = const [];
  List<Wire> _wires = const [];
  Map<String, Offset> _tidied = const {};

  /// What the core said last, and what is not known to be saved yet.
  Saved _theirs = const {};
  Saved? _mine;
  Saved get _saved => _mine ?? _theirs;
  late Layout _layout = layoutOf(const [], const [], const {}, const {});

  /// What was there before tidying.
  Saved? _before;
  bool? _wantsSnap;

  var _waiting = <String, Place?>{};
  bool _isSending = false, _isGone = false;

  /// How often the core had placed cards in the state that shows, and in the first one that has all of ours.
  int _placed = 0, _known = 0;

  Map<String, Offset> get places => _places;
  Map<String, Offset> _places = const {};

  /// Why the places could not be saved.
  String? get trouble => _trouble;
  String? _trouble;

  /// Whether cards land on the lines of the grid. It is not saved, because a card between the lines
  /// says enough.
  bool get isSnapping => _wantsSnap ?? isOnGrid(_saved);

  /// Whether tidying was the last thing, so that it can be taken back.
  bool get isTidied => _before != null;

  /// What the core says, and the cards and wires that it leads to.
  void show(Project state, List<Card> cards, List<Wire> wires) {
    final flat = [for (final card in cards) folded(card)];
    if (!listEquals(flat, _flat) || !listEquals(wires, _wires)) _tidied = tidying.tidy(flat, wires);
    _cards = cards;
    _flat = flat;
    _wires = wires;
    _theirs = _savedIn(state);
    _placed = state.placed;
    _settle();
    _place();
  }

  /// Moves a card. Those that were placed next to it stay where they are.
  void put(String name, Offset at) {
    _before = null;
    _change(placing(_layout, name, at));
  }

  /// Where a new card goes that this one feeds, with its connection point here.
  Place beside(String from, Offset at, {bool isChart = false}) => layouts.beside(_layout, from, at, isSnapping: isSnapping, low: isChart ? chartPoint : null);

  void snap(bool isSnapping) {
    _wantsSnap = isSnapping;
    if (isSnapping) {
      _before = null;
      _change(snapping(_layout));
    } else {
      _tell();
    }
  }

  /// Puts all cards in order, or back to where they were.
  void tidy() {
    final before = _before;
    _before = before == null && _saved.isNotEmpty ? _saved : null;
    // Also those with a file that nobody can read.
    _change({for (final card in _cards) card.name: before?[card.name]});
  }

  void _change(Changes changes) {
    if (changes.isEmpty) return _tell();
    final next = {..._saved, for (final MapEntry(:key, :value) in changes.entries) key: ?value};
    changes.forEach((name, place) => place == null ? next.remove(name) : null);
    _mine = next;
    _waiting.addAll(changes);
    _place();
    _send();
  }

  Future<void> _send() async {
    if (_isSending) return;
    _isSending = true;
    final before = (_trouble, isSnapping);
    try {
      while (_waiting.isNotEmpty) {
        final cards = {for (final MapEntry(:key, :value) in _waiting.entries) key: value == null ? null : saidOf(value)};
        _waiting = {};
        _known = (await _server.post('/places', {'cards': cards}) as Json)['placed'];
      }
      _trouble = null;
    } on Object catch (error) {
      _waiting = {};
      _mine = null;
      _trouble = wordsOf(error);
    }
    _isSending = false;
    _settle();
    // Most often, everything is where it was put already.
    if (_lay() || before != (_trouble, isSnapping)) _tell();
  }

  /// An older state can still be on its way. It would make the cards jump back for a moment.
  void _settle() => _isSending || _placed < _known ? null : _mine = null;

  void _place() {
    _lay();
    _tell();
  }

  /// Gives whether a card is somewhere else now.
  bool _lay() {
    _layout = layoutOf(_flat, _wires, _tidied, _saved);
    final places = roomFor(_cards, _layout.places);
    if (mapEquals(places, _places)) return false;
    _places = places;
    return true;
  }

  void _tell() => _isGone ? null : notifyListeners();

  @override
  void dispose() {
    _isGone = true;
    super.dispose();
  }
}
