// The wall: all files of a folder beside each other. What a table of the project says about them,
// such as labels or what a model guessed, gives the groups, the order and the mistakes.

import 'dart:async';
import 'dart:math';

import 'package:flutter/widgets.dart' hide Column;

import '../../core/door.dart';
import '../../core/server.dart';
import '../../core/things.dart';
import '../../panel/sift.dart' show HeavyRead;
import '../../parts/chart/words.dart' show percentWords;
import '../../parts/list.dart';
import '../../parts/field.dart';
import '../../parts/choice.dart' show Tick;
import '../../state.dart' show inGroups;
import '../lens.dart';
import '../span.dart';
import 'plan.dart';
import 'thumbs.dart';
import 'told.dart';
import 'wall_picked.dart';
import 'wall_sides.dart';
import 'wall_view.dart';

final _pictures = RegExp(r'\.(png|jpe?g|gif|webp)$', caseSensitive: false);
bool isPicture(String name) => _pictures.hasMatch(name);

class WallLens extends Lens {
  WallLens({required this.server, required this.step, required this.result, required this.things, required this.onOpen, this.ofTable, String? picked, WallLens? before}) : _tile = before?.tile ?? 96, _before = before == null ? null : (told: before.told?.from, order: before.order) {
    _folders = Told.folders(things.names);
    _order = Order(group: _folders == null ? null : Told.folder);
    _picked = picked == null ? null : things.names.indexOf(picked);
    if (_picked == -1) _picked = null;
    span.addListener(_onSpan);
    _plan();
    unawaited(_findTellings());
  }

  final Server server;
  final String step;
  final String? result;
  final Things things;

  /// The table that this wall shows as pictures. Then only the files in it stand here at first.
  final ({String step, String? result})? ofTable;

  /// Shows one file by itself.
  final ValueChanged<String> onOpen;

  late final thumbs = Thumbs((thing, signal) => server.fetchImage(step, result, things.names[thing], signal: signal));

  // What tables say.

  /// How somebody had it before the files were made anew. It is as before if the same table is there.
  final ({Telling? told, Order order})? _before;

  late final Column? _folders;

  /// The tables that say something about the files. Nothing until that is known.
  List<Telling>? get tellings => _tellings;
  List<Telling>? _tellings;
  Told? get told => _told;
  Told? _told;

  /// Why the table could not be read, or how heavy that is.
  String? get trouble => _trouble;
  String? _trouble;
  HeavyRead? get asks => _asks;
  HeavyRead? _asks;
  Telling? _asked;
  final _signal = Signal();

  Future<void> _findTellings() async {
    try {
      final all = await server.tellersOf(step, result, signal: _signal);
      if (isGone) return;
      _tellings = all;
      final wanted = _before?.told == null ? ofTable : (step: _before!.told!.step, result: _before.told!.result);
      if (all.isNotEmpty) await readTold(all.where((one) => one.step == wanted?.step && one.result == wanted?.result).firstOrNull ?? _best(all));
    } on Object catch (error) {
      if (isGone || _signal.isOver) return;
      _tellings ??= const [];
      _trouble = wordsOf(error);
    }
    tell();
  }

  /// The one with a guess says most.
  static Telling _best(List<Telling> all) => all.where((one) => one.columns.any((column) => isGuess(column.name))).firstOrNull ?? all.first;

  /// So many columns are read. The others do not show.
  static const _mostColumns = 12;

  /// Reads what this table says, and groups by it.
  Future<void> readTold(Telling from, {bool knows = false}) async {
    _asked = from;
    try {
      final said = await server.told(step, result, from, [for (final one in from.columns.take(_mostColumns)) one.name], knows: knows, signal: _signal);
      if (isGone || _asked != from) return;
      _trouble = null;
      if (said['asks'] case final Json asks) {
        _asks = HeavyRead(asks);
        return tell();
      }
      _asks = null;
      _told = Told.of(from, said, things.names.length);
      final pair = pairIn(columns), group = columns.where((one) => !one.isNumber && one.words!.length <= _mostGroups).firstOrNull;
      final before = _before;
      final isAsBefore = before != null && before.told?.step == from.step && before.told?.result == from.result;
      _order = isAsBefore ? before.order : Order(group: pair != null ? pair.truth.name : group?.name, by: pair != null ? Order.byMistake : Order.byName, isOnlyTold: from.step == ofTable?.step && from.result == ofTable?.result);
      _plan();
    } on Object catch (error) {
      if (!isGone && !_signal.isOver) _trouble = wordsOf(error);
    }
    tell();
  }

  void sayYes() => _asked == null ? null : unawaited(readTold(_asked!, knows: true));

  /// More of them are no groups.
  static const _mostGroups = 1000;

  List<Column> get columns => [?_folders, ...?_told?.columns];

  // What stands on it.

  Order get order => _order;
  late Order _order;
  set order(Order next) {
    _order = next;
    _plan();
    toTop.value++;
    tell();
  }

  /// All groups, and those that show.
  late Plan all, plan;

  /// Goes up when the wall begins anew, and then it shows its top.
  final toTop = ValueNotifier(0);

  void _plan() {
    all = Plan(things.names, columns, _order, told: _told);
    if (_order.only != null && !all.groups.any((one) => one.name == _order.only)) _order = _order.copy(only: () => null);
    plan = _order.only == null ? all : all.only(_order.only);
    _placeOf = _known = null;
    final old = span;
    span = Span(max(1, plan.many).toDouble());
    old.removeListener(_onSpan);
    span.addListener(_onSpan);
  }

  int? _known;

  /// How many of all files have both a guess and what they are.
  int get known => _known ??= all.pair == null ? 0 : Iterable<int>.generate(things.names.length).where((thing) => isWrong(all.pair!, thing) != null).length;

  /// Which places show, for the strip below. The wall says it, and somebody can move it there.
  Span span = Span(1);
  bool _isTold = false;
  final goTo = ValueNotifier<int?>(null);

  void _onSpan() {
    if (!_isTold) goTo.value = span.from.round();
  }

  /// The wall shows these places now.
  void sees(int from, int to) {
    _isTold = true;
    span.show(from.toDouble(), to.toDouble());
    _isTold = false;
  }

  /// How large a tile is.
  double get tile => _tile;
  double _tile;
  static const least = 16.0, most = 420.0;
  set tile(double next) {
    _tile = next.clamp(least, most);
    tell();
  }

  // What is picked.

  int? _picked;
  int? get pickedThing => _picked;
  @override
  String? get name => _picked == null ? null : things.names[_picked!];

  Map<int, int>? _placeOf;

  /// Where a file stands, or nothing if it does not show.
  int? placeOf(int thing) => (_placeOf ??= {for (var place = 0; place < plan.many; place++) plan.thingAt(place): place})[thing];
  int? get pickedPlace => _picked == null ? null : placeOf(_picked!);

  void pickPlace(int? place, {bool isShown = false}) {
    _picked = place == null || plan.many == 0 ? null : plan.thingAt(place.clamp(0, plan.many - 1));
    if (isShown && place != null) bring.value = place;
    tell();
  }

  /// A place that has to be seen. The wall puts nothing in here once it did that.
  final bring = ValueNotifier<int?>(null);

  void openPicked() => name == null ? null : onOpen(name!);

  /// The next wrong one, or the one before, from what is picked.
  void toWrong(int by) {
    final pair = plan.pair;
    if (pair == null || plan.many == 0) return;
    var place = pickedPlace ?? (by > 0 ? -1 : plan.many);
    while (true) {
      place += by;
      if (place < 0 || place >= plan.many) return;
      if (isWrong(pair, plan.thingAt(place)) ?? false) return pickPlace(place, isShown: true);
    }
  }

  @override
  String get words {
    final many = things.names.length, what = things.names.every(isPicture) ? (many == 1 ? 'picture' : 'pictures') : (many == 1 ? 'file' : 'files');
    final wrong = all.wrong, shown = plan.many;
    return [
      shown == many ? '${inGroups(many)} $what' : '${inGroups(shown)} of ${inGroups(many)} $what',
      if (all.pair != null && shown == many && known > 0) '${inGroups(wrong)} wrong, ${percentWords(wrong / known * 100)}',
    ].join(', ');
  }

  @override
  Widget stage(BuildContext context) => WallView(this);
  @override
  Widget groups(BuildContext context) => WallGroups(this);
  @override
  Widget overview(BuildContext context) => WallOverview(this);
  @override
  Widget picked(BuildContext context) => WallPicked(this);

  @override
  List<Widget> tools(BuildContext context) => [
    TextField(words: 'Find files', hint: 'Find', value: order.find, isSearch: true, isLow: true, width: 140, onType: (words) => order = order.copy(find: words)),
    if (plan.pair != null) Tick('Only wrong', isOn: order.isOnlyWrong, onTurn: (isOn) => order = order.copy(isOnlyWrong: isOn)),
    PickList(
      words: 'Order', isLow: true, value: '${order.by}${order.isDown ? '-' : ''}', all: [
        if (plan.pair != null) const Choice(Order.byMistake, words: 'Surest mistakes first'),
        const Choice(Order.byName, words: 'By name'),
        for (final one in columns) if (one.isNumber) ...[Choice(one.name, words: '${one.name}, low first'), Choice('${one.name}-', words: '${one.name}, high first')],
      ],
      onPick: (value) => order = value.endsWith('-') ? order.copy(by: value.substring(0, value.length - 1), isDown: true) : order.copy(by: value, isDown: false),
    ),
  ];

  @override
  bool onKey(KeyEvent event) {
    final letter = event.character;
    if (letter == '+' || letter == '=') {
      tile *= 1.25;
    } else if (letter == '-') {
      tile /= 1.25;
    } else if (letter == 'n' || letter == 'N') {
      toWrong(letter == 'n' ? 1 : -1);
    } else {
      return false;
    }
    return true;
  }

  @override
  void dispose() {
    _signal.abort();
    thumbs.dispose();
    span.dispose();
    toTop.dispose();
    goTo.dispose();
    bring.dispose();
    super.dispose();
  }
}
