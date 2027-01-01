// The app from its start to its end, with a core that is made up.

import 'dart:async';
import 'dart:ui';
import 'package:cakrawala_app/board.dart';
import 'package:cakrawala_app/code/edits.dart' show CodeRead;
import 'package:cakrawala_app/core/door.dart';
import 'package:cakrawala_app/core/launch.dart';
import 'package:cakrawala_app/desk.dart';
import 'package:cakrawala_app/main.dart';
import 'package:cakrawala_app/panel/areas.dart' show Arrangement, usual;
import 'package:flutter/widgets.dart' hide Canvas;
import 'package:flutter_test/flutter_test.dart';
import 'see.dart';
import 'system/fake.dart';
import 'whole.dart';

class MadeCore implements Core {
  @override
  final Whole door = Whole();
  final _end = Completer<int>();

  /// What the core has in its file, and what was changed. `wrong` is what it says instead.
  final kept = <String, dynamic>{
    'ask_from': 'extreme', 'time': null, 'memory': null, 'disk': null, 'terminal': false, 'file': '/home/you/.local/share/cakrawala/settings.toml', 'version': '0.1.0',
  };
  final changes = <Json>[];
  Object? wrong;

  @override
  Future<Json> settings(Json changed) async {
    if (wrong case final wrong?) throw wrong;
    if (changed.isNotEmpty) changes.add(changed);
    return {...kept..addAll(changed)};
  }

  /// What was asked for new projects, and what the next one gives. `slow` holds it back.
  final asked = <String>[];
  Made gives = (at: 1, name: 'cafe', folder: '/home/you/Cakrawala/cafe', step: null, leftOut: 0);
  Object? wrongMade;
  Completer<void>? slow;

  @override
  void cancel() {
    asked.add('cancel');
    wrongMade = const Refusal('trouble', 'It was cancelled');
    slow?.complete();
  }

  Future<Made> _make(String what) async {
    asked.add(what);
    await slow?.future;
    if (wrongMade case final wrong?) throw wrong;
    return gives;
  }

  Completer<void>? slowPlace;

  @override
  Future<Place> place({String? name, String? data, String? around}) async {
    await slowPlace?.future;
    final own = name ?? data?.split('/').last.split('.').first ?? '';
    return (name: own, folder: '${around ?? '/home/you/Cakrawala'}/${own.isEmpty ? 'project' : own.replaceAll(' ', '-')}');
  }

  @override
  Future<Made> make({required String name, required String folder, String? data}) => _make('$name in $folder with $data');

  @override
  Future<Made> example(String name) => _make('example $name');

  Object? wrongAtEnd;

  /// What was sent before it was stopped.
  List<(String, Object)>? before;

  @override
  Future<int> get end => _end.future;

  @override
  Future<void> stop() async {
    before ??= [...door.sent];
    door.close();
    if (wrongAtEnd case final wrong?) throw wrong;
    die();
  }

  /// It is gone, for whatever reason.
  void die() => _end.isCompleted ? null : _end.complete(1);
}

Json tabOf(int at, String name) => {'at': at, 'name': name, 'folder': '/home/you/$name', 'is': null, 'mistakes': 0};
Json rowOf(List<Json> tabs, {int wanted = 1}) => {
  'tabs': tabs, 'wanted': {'at': wanted, 'times': 1}, 'has_terminal': false, 'arrangement': Arrangement.of(usual(), isHidden: false).json,
};

class Running {
  Running(this.tester);
  final WidgetTester tester;
  final fake = useFakeSystem(), cores = <MadeCore>[];

  /// What the next starts give. After that, each gives a core.
  final starts = <FutureOr<Core> Function()>[];
  final asked = <String?>[];
  MadeCore get core => cores.last;

  MadeCore made() => (cores..add(MadeCore())).last;

  Future<void> start({String? folder}) async {
    await tester.runAsync(letters);
    tester.view
      ..physicalSize = const Size(1440, 900)
      ..devicePixelRatio = 1;
    addTearDown(tester.view.reset);
    await tester.pumpWidget(RepaintBoundary(child: Main(folder: folder, start: ({folder, hasTerminal = false, from}) async {
      asked.add(folder);
      return starts.isEmpty ? made() : await starts.removeAt(0)();
    })));
    await settle(tester);
  }

  /// Two projects are open, and the first one shows.
  Future<void> open() async {
    await start();
    core.door.say('row', rowOf([tabOf(1, 'cafe'), tabOf(2, 'taxi')]));
    await settle(tester);
    core.door.say('state', cafeWith());
    await settle(tester);
  }

  Future<void> chooseTab(String title, {Json? state}) async {
    await tester.hitWords(title);
    core.door.say('state', state ?? cafeWith(changed: {'name': title}));
    await settle(tester);
  }

  Future<AppExitResponse> exit() async {
    final said = tester.binding.handleRequestAppExit();
    await settle(tester);
    return said;
  }

  Desk deskOf(int at) => (tester.state(find.byWidgetPredicate((one) => one is Board && one.at == at, skipOffstage: false)) as dynamic).desk as Desk;

  /// Somebody typed in the code of `daily`, and the same file was changed outside before it was saved.
  Future<void> clash(int at) async {
    final edit = deskOf(at).edits.of('daily');
    edit.reading()(CodeRead({'run': null, 'file': 'nodes/daily.sql', 'text': 'old', 'version': 'v old', 'why': null}));
    edit.type('mine');
    core.door.answer = (path, body) => !path.endsWith('/daily/code') || body == null ? null : (body as Json)['before'] != 'v theirs'
        ? {'version': null, 'now': {'text': 'theirs', 'version': 'v theirs'}} : {'version': 'v mine', 'now': null};
    await tester.pump(const Duration(seconds: 1));
    await settle(tester);
    expect(edit.standing.is_, 'changed');
  }

  Future<void> close() async {
    await tester.pumpWidget(const SizedBox());
    await tester.pump(const Duration(seconds: 10));
  }
}
