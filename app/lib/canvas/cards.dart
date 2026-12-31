// What a card and a wire are, how large a card is and where its connection points lie.
// Knows nothing of widgets.

import 'dart:math';
import 'dart:ui';

import '../knobs/knobs.dart';
import '../same.dart';
import '../state.dart' show Knob;
import 'grid.dart';

/// A connection point. Its shape is `table`, `value` or `file`.
typedef Port = ({String name, String shape});

/// The tone is a meaning that has a colour: `light`, `medium`, `heavy`, `extreme` or `note`.
typedef Grade = ({String word, String tone});

/// How a card stands, with a sign and its colour. `seconds` is since when it runs. The card then
/// counts on by itself.
typedef Foot = ({String mark, String? tone, String text, double? seconds});

/// What a card shows of its result: a single value, or a picture once it is there. One from an
/// earlier run is dim.
class CardLook {
  const CardLook.value(String this.value, {required this.isOld}) : picture = null;
  const CardLook.picture(this.picture, {required this.isOld}) : value = null;

  final String? value;
  final String? picture;
  final bool isOld;

  bool get isPicture => value == null;

  @override
  bool operator ==(Object other) => other is CardLook && other.value == value && other.picture == picture && other.isOld == isOld;
  @override
  int get hashCode => Object.hash(value, picture, isOld);
}

class Card {
  Card({
    required this.name, required this.kind, required this.foot, this.grade, this.growth, this.work, this.inputs = const [], this.results = const [],
    this.knobs = const [], this.isOpen = false, this.look, this.mark, this.isWrong = false, this.isData = false, this.chart,
  });

  final String name;

  /// What it runs in, or the file of data.
  final String kind;

  /// How heavy it is. Data has none.
  final Grade? grade;

  /// How its work grows with the data, such as O(n).
  final String? growth;

  /// How much it has to go through.
  final ({String text, bool isGuess})? work;
  final List<Port> inputs;
  final List<Port> results;

  /// What can be changed about it without its code.
  final List<Knob> knobs;

  /// Whether it shows them. If not, one line says how many there are.
  final bool isOpen;
  final CardLook? look;
  final Foot foot;

  /// What stands above it, in a frame around it.
  final String? mark;

  /// Its step has a mistake, so nobody knows its grade.
  final bool isWrong;

  /// Nothing leads into data.
  final bool isData;

  /// Of a chart. What is on it is drawn by the app, so only that knows how large it is.
  final Size? chart;

  late final Size size = chart ?? _sizeOf(this);

  /// All that it says. Two cards that say the same are the same, so that only what changed is drawn again.
  late final List<Object?> _all = [
    name, kind, grade?.word, grade?.tone, growth, work?.text, work?.isGuess, for (final port in [...inputs, null, ...results]) ...[port?.name, port?.shape], knobs, isOpen,
    look?.value, look?.picture, look?.isOld, foot.mark, foot.tone, foot.text, foot.seconds, mark, isWrong, isData, chart?.width, chart?.height,
  ];

  @override
  bool operator ==(Object other) => identical(this, other) || (other is Card && sayTheSame(other._all, _all));
  @override
  late final int hashCode = Object.hash(name, kind, foot.text);

  Card copy({List<Knob>? knobs, bool? isOpen, String? mark, bool hasGrade = true}) => Card(
    name: name, kind: kind, foot: foot, grade: hasGrade ? grade : null, growth: growth, work: work, inputs: inputs, results: results,
    knobs: knobs ?? this.knobs, isOpen: isOpen ?? this.isOpen, look: look, mark: mark ?? this.mark, isWrong: isWrong, isData: isData, chart: chart,
  );
}

/// All words of a card, for whoever hears them. How long it runs is not in there, or it would be read again and again.
String wordsOfCard(Card card, {bool isChosen = false}) => [
  card.mark, card.name, if (isChosen) 'chosen', card.grade?.word, card.kind, card.growth, for (final port in [...card.inputs, ...card.results]) port.name,
  if (card.knobs.isNotEmpty) ...[foldWords(card.knobs), changedWords(card.knobs.where((knob) => knob.isSet).length)],
  if (card.isOpen) for (final knob in shownOf(card.knobs).shown) '${knob.name} ${knob.value ?? noValue}',
  card.look?.value, '${card.foot.mark} ${card.foot.text}'.trim(), if (hasRoom(card)) card.work?.text,
].where((words) => words != null && words.isNotEmpty).join(', ');

/// `result` is nothing if it comes from the answer of a choice, or only says what comes first. The
/// label is such as the answer that it stands for.
typedef Wire = ({String from, String? result, String to, String? input, String? label});

/// Whether a wire fades, so that those of the chosen card stand out. One that was clicked never does.
bool isCalm(Wire wire, String? chosen, Wire? picked) => chosen != null && wire != picked && wire.from != chosen && wire.to != chosen;

// All of these are whole squares, so connection points lie on grid lines.
const _firstPoint = 3 * square, _belowPoints = square, _value = 2 * square, _picture = 4 * square;
const _narrowest = 6 * square, _widest = 13 * square, _narrowestPicture = 9 * square, _widestKnobs = 15 * square;

/// A value that can be changed, and the air between two of them.
const knobHeight = 30.0, betweenKnobs = 5.0;

/// The line that says how many more there are.
const moreHeight = 20.0;

/// Above the first and below the last, at least.
const _aboveKnobs = 2.0, _underKnobs = 10.0;

/// The line that opens and folds them, and the air above it.
const _fold = 30.0, _aboveFold = 2 * square - _fold;

/// The sign in front of that line, and the air around the words.
const _inFold = 26.0;

/// Beside them, on a card.
const besideKnobs = 10.0;

/// Around the name in one of them.
const _inKnob = 18.0;

/// The width of a character in each line, about. What is longer is cut with a sign.
const _ofHead = 7.5, _ofKind = 6.8, _ofPoint = 7.6, _ofGrowth = 7.6;

/// Of a single value: a digit, and what stands between them.
const _ofDigit = 11.2, _ofPointInNumber = 6.4;

/// So much more room a number gets than it needs, or it would look squeezed in.
const _air = 1.25;

/// Between two texts in one line.
const _between = 8.0, _sides = 22.0;

/// The room that is always there in the last line for how the step stands, in characters.
const _stands = 'not run yet'.length;

bool _isNumber(String value) => RegExp(r'^-?[\d,]+(\.\d+)?$').hasMatch(value);
double _wideOfValue(String value) => value.runes.fold(0, (wide, letter) => wide + ('.,-'.runes.contains(letter) ? _ofPointInNumber : _ofDigit));
double _whole(double length) => (length / square).ceil() * square;

/// Whether a line may be longer than there is room for.
bool isLongHead(int characters, double width) => characters * _ofHead > width - _sides;
bool isLongKind(int characters, double width) => characters * _ofKind > width - _sides;
bool isLongPoint(int characters, double width) => characters * _ofPoint > width - _sides;
bool isLongValue(String value, double width) => _wideOfValue(value) > width - _sides;

Size _sizeOf(Card card) {
  final Card(:grade, :growth, :work, :look, :knobs) = card;
  final points = [...card.inputs, ...card.results];
  final longest = [
    (card.name.length + (grade == null ? 0 : grade.word.length + 2)) * _ofHead,
    card.kind.length * _ofKind + (growth == null || growth.isEmpty ? 0 : growth.length * _ofGrowth + _between),
    (work == null ? 0 : _stands + work.text.length) * _ofKind + _between,
    for (final point in points) point.name.length * _ofPoint,
  ].reduce(max);
  // So that hardly any number is cut. A text can be of any length.
  final value = _isNumber(look?.value ?? '') ? look!.value! : '';
  final wide = min(_widest, _whole(max(longest, value.isEmpty ? 0 : _air * _wideOfValue(value) + _between) + _sides));
  final ofKnobs = [for (final knob in shownOf(knobs).shown) knob.name.length * _ofPoint + _inKnob + widthOfKnob(knob)];
  // The same when they do not show, so that no card beside it moves when it opens.
  final wideOfKnobs = ofKnobs.isEmpty ? 0.0 : min(_widestKnobs, _whole(ofKnobs.reduce(max) + 2 * besideKnobs));
  final wideOfFold = knobs.isEmpty ? 0.0 : _whole('${foldWords(knobs)}${changedWords(knobs.length)}'.length * _ofKind + _inFold + _sides);
  return Size(
    [look?.isPicture ?? false ? _narrowestPicture : _narrowest, wide, wideOfKnobs, wideOfFold].reduce(max),
    _firstPoint + points.length * square + heightOfKnobs(knobs, isOpen: card.isOpen) + heightOfLook(look) + _belowPoints,
  );
}

/// The words on a card far away: how large they may be.
typedef Simple = ({double name, double title, double word, double least});

/// What a card says of a step with a mistake, far away.
const hasMistake = 'has a mistake';

/// The width of a strong and of a plain letter, about, for each pixel of its size.
const _strong = 0.6, _plain = 0.56;

/// From one line to the next there.
const simpleLine = 1.1;

/// Beside these words.
const _besideSimple = 8.0;

/// How large the name and the word below it are far away, as large as fits. The title of a chart is
/// its name. `isLong` is whether the name has to be cut all the same.
({double name, double word, bool isLong}) simpleOf(Card card, Simple most) {
  final Size(:width, :height) = card.size;
  final room = width - 2 * _besideSimple, letters = _strong * (card.chart == null ? card.name : card.kind).length;
  final name = max(most.least, min(card.chart == null ? most.name : most.title, letters == 0 ? double.infinity : (room / letters).floorToDouble()));
  final said = card.isWrong ? hasMistake : card.grade?.word ?? '';
  final word = min(most.word, (room / (_plain * max(1, said.length))).floorToDouble());
  // On two lines, those words are larger.
  final below = (height - _besideSimple / 2) / simpleLine - name;
  return (name: name, word: card.isWrong ? max(word, min(most.word, (below / 2).floorToDouble())) : word, isLong: name * letters > room);
}

/// How wide the part with the value is. It has room for a few more digits, so that the card does
/// not change with every click.
double widthOfKnob(Knob knob) {
  double wide(String text) => (text.length * _ofPoint).ceilToDouble();
  final own = wide(knob.value ?? noValue);
  return switch (knob.takes) {
    'whole' || 'number' => 44 + (own + 8).clamp(40, 100),
    'text' => (own + 10).clamp(60, 140),
    'switch' => knob.value == null ? 85 : 56,
    _ => min(140, [own, ...?knob.options?.map(wide)].reduce(max) + 28),
  };
}

/// What the line says that opens and folds them.
String foldWords(List<Knob> knobs) => '${knobs.length} ${knobs.length == 1 ? 'setting' : 'settings'}';
String changedWords(int many) => many == 0 ? '' : '$many changed';

/// The part of a card with what can be changed.
double heightOfKnobs(List<Knob> knobs, {required bool isOpen}) => knobs.isEmpty ? 0 : _aboveFold + _fold + (isOpen ? _heightOfOpen(knobs) : 0);
double _heightOfOpen(List<Knob> knobs) => _whole(_aboveKnobs + heightOfLines(knobs) + _underKnobs);

double heightOfLines(List<Knob> knobs) {
  final (:shown, :more) = shownOf(knobs);
  return shown.length * (knobHeight + betweenKnobs) - betweenKnobs + (more > 0 ? moreHeight : 0);
}

/// Where the line that opens them is, below the top of the card.
({double top, double height})? foldOf(Card card) {
  if (card.knobs.isEmpty) return null;
  final points = card.inputs.length + card.results.length;
  // As far below the last connection point as the last line of a card without them.
  return (top: _firstPoint + (points + 1) * square - _foot + _aboveFold, height: _fold);
}

/// Where the first one is, below the top of the card.
double topOfKnobs(Card card) {
  final (:top, :height) = foldOf(card)!;
  final air = _heightOfOpen(card.knobs) - heightOfLines(card.knobs);
  return top + height + _aboveKnobs + ((air - _aboveKnobs - _underKnobs) / 2).floorToDouble();
}

/// An arrow, a tick or the sign of a menu in the line of a value, or whether the card is open, and
/// its corner in the card: `less`, `greater`, `hide`, `tick`, `open` or `folded`.
typedef CardSign = ({String kind, bool isChanged, double x, double y});

/// The side of a sign, and of what one clicks to have less or more.
const signSize = 11.0, _arrow = 22.0;

/// Where the signs of all lines are, because a card has one drawing for all of them. They are
/// at the same place as those of the real fields.
List<CardSign> signsOf(Card card) {
  final right = card.size.width - besideKnobs - 2, fold = foldOf(card);
  if (fold == null) return const [];
  final first = card.isOpen ? topOfKnobs(card) : 0.0;
  return [
    (kind: card.isOpen ? 'open' : 'folded', isChanged: false, x: 11, y: fold.top + (fold.height + 1 - signSize) / 2),
    if (card.isOpen)
      for (final (i, knob) in shownOf(card.knobs).shown.indexed)
        for (final (kind, x) in switch (knob.takes) {
          'whole' || 'number' => [('less', right - widthOfKnob(knob) + (_arrow - signSize) / 2), ('greater', right - _arrow + (_arrow - signSize) / 2)],
          'one_of' => [('hide', right - 6 - signSize)],
          'switch' when knob.value == 'true' => [('tick', right - 8 - signSize)],
          _ => const <(String, double)>[],
        })
          (kind: kind, isChanged: knob.isSet, x: x, y: first + i * (knobHeight + betweenKnobs) + (knobHeight - signSize) / 2),
  ];
}

/// Whether the name or the value of a line may be longer than there is room for.
({bool name, bool value}) isLongKnob(Card card, Knob knob) {
  final wide = widthOfKnob(knob);
  final beside = switch (knob.takes) { 'whole' || 'number' => 50, 'text' => 6, 'one_of' => 26, _ => 0 };
  bool isLonger(String text, double room) => text.length * _ofPoint > room;
  return (name: isLonger(knob.name, card.size.width - 2 * besideKnobs - _inKnob - wide), value: isLonger(knob.value ?? noValue, wide - beside));
}

/// The last line of a card, with its edge.
const _foot = 27.0;

/// Whether the last line has room for the work too. If not, how the step stands matters more.
bool hasRoom(Card card) {
  final Card(:foot, :work) = card;
  if (work == null) return false;
  // While it runs, a sign and the time are next to it.
  final more = foot.seconds != null ? '⠋  59.9 s'.length : foot.mark.isEmpty ? 0 : 2;
  return (foot.text.length + more + work.text.length) * _ofKind + _between <= card.size.width - _sides;
}

/// How long something took or runs, in the words of the terminal.
String clockOf(double seconds) {
  // Rounded first, so that this never says 60.0 s.
  if (seconds < 59.95) return '${seconds.toStringAsFixed(1)} s';
  final whole = max(60, seconds.floor());
  return whole < 3600 ? '${whole ~/ 60} min ${whole % 60} s' : '${whole ~/ 3600} h ${whole % 3600 ~/ 60} min';
}

double heightOfLook(CardLook? look) => look == null ? 0 : look.isPicture ? _picture : _value;

/// How far a connection point is below the top of the card. Results come after inputs.
double heightOf(int index) => _firstPoint + index * square;

/// The only connection point of a chart, below its top.
const chartPoint = square;

/// Where a wire ends. If the card has no such input, at its top.
Offset inputPoint(Card card, Offset at, String? input) {
  final index = card.inputs.indexWhere((port) => port.name == input);
  return at.translate(0, index < 0 ? chartPoint : heightOf(index));
}

/// Where a wire starts. If the card has no such result, at its top.
Offset resultPoint(Card card, Offset at, String? result) {
  final index = card.results.indexWhere((port) => port.name == result);
  return at.translate(card.size.width, index < 0 ? square : heightOf(card.inputs.length + index));
}

/// Where a wire starts and ends. Nothing if one of its cards is not there.
(Offset, Offset)? endsOf(Wire wire, Map<String, Card> cards, Offset Function(String name) placeOf) {
  final start = cards[wire.from], end = cards[wire.to];
  if (start == null || end == null) return null;
  return (resultPoint(start, placeOf(wire.from), wire.result), inputPoint(end, placeOf(wire.to), wire.input));
}

/// How far a wire goes straight on before it bends.
const _bend = 30.0;

/// The same for this wire. One that goes back makes a wider turn, or it would hide behind the
/// cards.
double bendOf(Offset from, Offset to) => _bend + (max(0, from.dx - to.dx) / 4).clamp(0, 120);

/// A point that a wire goes through. `lean` is how much farther to the right the wire bends on its
/// way from here to the next point.
typedef Stop = ({Offset at, double lean});
Stop stopAt(Offset at, {double lean = 0}) => (at: at, lean: lean);

/// The two points that pull a wire on its way between two others.
(Offset, Offset) pullsOf(Stop from, Offset to) {
  final bend = bendOf(from.at, to);
  return (from.at.translate(bend + from.lean, 0), to.translate(from.lean - bend, 0));
}

(Stop, Offset) _middlePart(List<Stop> points) => (points[points.length ~/ 2 - 1], points[points.length ~/ 2].at);

/// Both halves of a part are the same, so its middle is in the middle of its ends. Of what
/// pulls it aside, three quarters arrive there.
Offset middleOf(List<Stop> points) {
  final (from, to) = _middlePart(points);
  return (from.at + to) / 2 + Offset(from.lean * 0.75, 0);
}

/// The way of a wire through these points, with an arrow of this size in its middle.
Path wayOf(List<Stop> points, Size arrow) {
  final path = Path()..moveTo(points.first.at.dx, points.first.at.dy);
  for (var i = 1; i < points.length; i++) {
    final to = points[i].at;
    final (first, second) = pullsOf(points[i - 1], to);
    path.cubicTo(first.dx, first.dy, second.dx, second.dy, to.dx, to.dy);
  }
  final tip = arrowOf(points, arrow);
  return path
    ..moveTo(tip[0].dx, tip[0].dy)
    ..lineTo(tip[1].dx, tip[1].dy)
    ..lineTo(tip[2].dx, tip[2].dy);
}

/// The three points of that arrow. Its size is how long and how wide it is.
List<Offset> arrowOf(List<Stop> points, Size arrow) {
  final (from, to) = _middlePart(points);
  final middle = middleOf(points);
  // Where the wire goes in its middle: `along` it and, for the two sides, across.
  // A level stretch goes to the right, however short it is.
  final way = Offset(points.length > 2 ? 1 : to.dx - from.at.dx - bendOf(from.at, to), to.dy - from.at.dy);
  final along = way == Offset.zero ? Offset.zero : way / way.distance;
  Offset point(double forward, double aside) => middle + along * forward + Offset(-along.dy, along.dx) * aside;
  return [point(-arrow.width / 2, -arrow.height / 2), point(arrow.width / 2, 0), point(-arrow.width / 2, arrow.height / 2)];
}
