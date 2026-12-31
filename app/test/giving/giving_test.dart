// Copying and saving a result. The core and the system are made up, so no clipboard and no disk of this
// computer is touched.

import 'dart:async';
import 'dart:convert';
import 'dart:io' show HttpException;
import 'dart:ui' as ui;

import 'package:cakrawala_app/core/door.dart';
import 'package:cakrawala_app/core/here.dart';
import 'package:cakrawala_app/giving/giving.dart';
import 'package:cakrawala_app/giving/of_step.dart';
import 'package:cakrawala_app/panel/results.dart';
import 'package:cakrawala_app/panel/seen.dart';
import 'package:cakrawala_app/panel/sifting.dart';
import 'package:cakrawala_app/parts/on_line.dart';
import 'package:cakrawala_app/parts/toast.dart';
import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';
import 'package:flutter_test/flutter_test.dart';

import '../cafe.dart';
import '../made_up.dart';
import '../panel/results_test.dart' show having, png, result;
import '../panel/screen.dart';
import '../see.dart';
import '../system/fake.dart';

const svg = '<svg xmlns="http://www.w3.org/2000/svg" width="30" height="20"><rect width="30" height="20" fill="#ff0000"/></svg>';

/// What the app put on the clipboard as text.
List<String> hearClipboard() {
  final copied = <String>[], messenger = TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger
    ..setMockMethodCallHandler(SystemChannels.platform, (call) async {
      if (call.method == 'Clipboard.setData') copied.add((call.arguments as Map)['text'] as String);
      return null;
    });
  addTearDown(() => messenger.setMockMethodCallHandler(SystemChannels.platform, null));
  return copied;
}

/// Presses it, and waits until it is like that, if something is wanted.
Future<void> use(WidgetTester tester, String about, {bool Function()? until}) async {
  await tester.tap(press(about));
  await letGo(tester, until: until);
}

/// Lets pictures be made, and streams end, which takes real time, and more of it on a busy computer.
Future<void> letGo(WidgetTester tester, {bool Function()? until}) async {
  for (var i = 0; i < 6 || i < 300 && until?.call() == false; i++) {
    await tester.runAsync(() => Future<void>.delayed(const Duration(milliseconds: 15)));
    await tester.pump(const Duration(milliseconds: 1));
  }
}

/// Its size and its first point.
Future<String> seen(WidgetTester tester, Uint8List png) async => (await tester.runAsync(() async {
  final image = (await (await ui.instantiateImageCodec(png)).getNextFrame()).image, points = (await image.toByteData())!;
  return '${image.width} x ${image.height} ${points.buffer.asUint8List(0, 4)}';
}))!;

Object? answer(Asked asked, {Json? copy, Object? csv, Object? file}) => switch (asked.path.split('?').first.split('/').last) {
  'copy' => copy, 'csv' => csv, 'file' => file, _ => usualAnswer(asked),
};

void main() {
  testWidgets('a picture is copied as one that others can paste, and saved as it is', (tester) async {
    final system = useFakeSystem(choice: '/home/me/mine.png'), screen = Screen(step: 'chart', answer: (asked) => answer(asked, file: png));
    await showScreen(tester, screen);
    await use(tester, 'Copy the picture, picture of chart', until: () => system.copied != null);
    expect(await seen(tester, system.copied!), await seen(tester, png));
    expect(screen.toasts.said, 'Copied the picture.');
    await use(tester, 'Download the picture, picture of chart');
    expect(system.asked.last, 'file chart-picture.png');
    expect(system.saved['/home/me/mine.png'], png);
    expect(screen.toasts.said, 'Saved as mine.png.');
  });

  testWidgets('a drawing is copied twice as large and only as a picture, because its file can have more in it than shows', (tester) async {
    final system = useFakeSystem(choice: '/a.svg'), bytes = utf8.encode(svg);
    await showScreen(tester, Screen(state: having('chart', {'results': [result('picture', 'svg', name: 'plan')]}), step: 'chart', answer: (asked) => answer(asked, file: bytes)));
    await use(tester, 'Copy the picture, plan of chart', until: () => system.copied != null);
    expect(await seen(tester, system.copied!), '60 x 40 [255, 0, 0, 255]');
    await use(tester, 'Download the picture, plan of chart');
    expect(system.asked.last, 'file chart-plan.svg');
    expect(system.saved['/a.svg'], bytes);
  });

  testWidgets('what is no picture is not copied, and a sentence says why', (tester) async {
    final system = useFakeSystem(), screen = Screen(step: 'chart', answer: (asked) => answer(asked, file: Uint8List.fromList([1, 2, 3])));
    await showScreen(tester, screen);
    await use(tester, 'Copy the picture, picture of chart', until: () => screen.toasts.said.isNotEmpty);
    expect(system.copied, isNull);
    expect(screen.toasts.said, 'This picture is broken.');
  });

  testWidgets('what the core says is a sentence with a capital letter', (tester) async {
    useFakeSystem();
    final screen = Screen(step: 'chart', answer: (asked) => asked.path.contains('/file') ? throw const Refusal('gone', 'the file is gone') : usualAnswer(asked));
    await showScreen(tester, screen);
    await use(tester, 'Copy the picture, picture of chart', until: () => screen.toasts.said.isNotEmpty);
    expect(screen.toasts.said, 'The file is gone.');
  });

  testWidgets('a value and a text are copied whole, without what only a terminal obeys', (tester) async {
    useFakeSystem(choice: '/x.txt');
    final copied = hearClipboard(), long = '\x1b[31mred\x1b[0m \x07and\tthen\n' * 30000;
    final screen = Screen(
      state: having('daily', {'results': [result('text', 'value', name: 'busiest'), result('text', 'log', name: 'report')]}),
      answer: (asked) => answer(asked, file: utf8.encode(asked.path.contains('busiest') ? 'Monday \n' : long)),
    );
    await showScreen(tester, screen);
    await use(tester, 'Copy the value, busiest of daily');
    expect(screen.toasts.said, 'Copied the value.');
    await use(tester, 'Copy the text, report of daily');
    expect(copied, ['Monday', 'red and\tthen\n' * 30000]);
    expect(screen.toasts.said, 'Copied the text.');
  });

  testWidgets('of a very long text the start is copied, and that is said', (tester) async {
    useFakeSystem();
    final copied = hearClipboard(), screen = Screen(
      state: having('daily', {'results': [result('text', 'txt')]}),
      answer: (asked) => answer(asked, file: Stream.fromIterable([for (var i = 0; i < 9; i++) Uint8List(1024 * 1024)..fillRange(0, 1024 * 1024, 97)])),
    );
    await showScreen(tester, screen);
    await use(tester, 'Copy the text, output of daily');
    expect(copied.single.length, mostText);
    expect(screen.toasts.said, 'Copied the first 8 MB of the text. Download it for all of it.');
  });

  testWidgets('a page and a file can only be saved, and a folder not at all', (tester) async {
    final system = useFakeSystem(choice: '/m.bin'), screen = Screen(
      state: having('daily', {'results': [result('nothing', 'folder', name: 'pictures'), result('file', 'bin', name: 'model'), result('page', 'html', name: 'report')]}),
      answer: (asked) => answer(asked, file: Uint8List.fromList([7])),
    );
    await showScreen(tester, screen);
    expect(press('Copy the page, report of daily'), findsNothing);
    expect(press('Download the page, report of daily'), findsOne);
    expect(find.text('A folder with files.'), findsOne);
    expect(press('Download the file, pictures of daily'), findsNothing);
    await use(tester, 'Download the file, model of daily');
    expect(system.asked.last, 'file daily-model.bin');
    expect(system.saved['/m.bin'], [7]);
  });

  testWidgets('a file that is the only result can be saved too', (tester) async {
    useFakeSystem(choice: '/m.bin');
    await showScreen(tester, Screen(state: having('daily', {'results': [result('file', 'bin')]}), answer: answer));
    expect(find.text('A file (bin).'), findsOne);
    expect(find.bySemanticsLabel(RegExp('^Download the file')), findsOne);
  });

  testWidgets('data that is no table has no signs, because the core gives none of it', (tester) async {
    final screen = Screen(
      state: having('sales', {'kind': 'data', 'file': 'data/photo.png', 'results': [result('picture', 'png', name: 'output')]}), step: 'sales',
      answer: (asked) => asked.path.contains('/file') ? throw const Refusal('no_result', 'this step has no result yet') : usualAnswer(asked),
    );
    await showScreen(tester, screen);
    await letGo(tester);
    expect(find.text('this step has no result yet.'), findsOne);
    expect(press('Copy the picture, output of sales'), findsNothing);
    expect(press('Download the picture, output of sales'), findsNothing);
  });

  testWidgets('a table is copied and saved with the order and the filters that show', (tester) async {
    final system = useFakeSystem(choice: '/home/me/daily.csv'), copied = hearClipboard();
    final screen = Screen(answer: (asked) => answer(asked, copy: {'text': 'day\tcups\n', 'rows': 100000, 'has_more': true}, csv: utf8.encode('day,cups\n=1,2\n')));
    await showScreen(tester, screen);
    await tap(tester, press('Sort by cups'));
    await use(tester, 'Copy the table, daily');
    final body = screen.door.asked.last.body! as Json;
    expect(body['sift'], {'sort': {'column': 'cups', 'down': false}, 'search': '', 'filters': <Object>[]});
    expect(body['knows'], isTrue, reason: 'it was read as a whole to sort it');
    expect(copied, ['day\tcups\n']);
    expect(screen.toasts.said, 'Copied the first 100,000 of 2 rows. Download it for all of them.');
    await use(tester, 'Download the table, daily');
    expect(system.asked.last, 'file daily.csv');
    expect((screen.door.asked.last.body! as Json)['sift'], body['sift']);
    expect(system.saved['/home/me/daily.csv'], [0xef, 0xbb, 0xbf, ...utf8.encode('day,cups\n=1,2\n')]);
  });

  testWidgets('a table is copied without what only a terminal obeys', (tester) async {
    final copied = hearClipboard();
    await showScreen(tester, Screen(answer: (asked) => answer(asked, copy: {'text': 'day\tcups\n\x1b[201~a\u0000\tb\r\n', 'rows': 1, 'has_more': false})));
    await use(tester, 'Copy the table, daily');
    expect(copied, ['day\tcups\na\tb\r\n']);
  });

  test('how many rows were copied is said as it is', () {
    expect(copiedWords(1, hasMore: false), 'Copied 1 row.');
    expect(copiedWords(12500, hasMore: false, of: 12500), 'Copied 12,500 rows.');
    expect(copiedWords(100000, hasMore: true, of: 840000), 'Copied the first 100,000 of 840,000 rows. Download it for all of them.');
    expect(copiedWords(100000, hasMore: true), 'Copied the first 100,000 rows. There are more: download it for all of them.');
  });

  test('a file is called like its step and its result', () {
    final state = cafeState(), sales = stepOf(state, 'sales'), chart = stepOf(state, 'chart'), daily = stepOf(state, 'daily');
    expect([fileOf(sales, 'output', 'csv'), fileOf(chart, 'picture', 'png'), fileOf(daily, 'output', 'csv'), fileOf(chart, 'model', '')],
        ['sales.csv', 'chart-picture.png', 'daily.csv', 'chart-model']);
  });

  testWidgets('a heavy table is only read after a yes, and then goes where it should', (tester) async {
    final system = useFakeSystem(choice: '/big.csv'), copied = hearClipboard();
    const asks = {'asks': {'words': 'heavy', 'grade': 'heavy', 'work': '60 GB to go through'}};
    Object? by(Asked asked, Object? then) => ((asked.body! as Json)['knows'] as bool) ? then : asks;
    final screen = Screen(answer: (asked) => switch (asked.path.split('/').last) {
      'csv' => by(asked, utf8.encode('a\n')), 'copy' => by(asked, {'text': 'a\n', 'rows': 1, 'has_more': false}), _ => usualAnswer(asked),
    });
    await showScreen(tester, screen);
    await use(tester, 'Download the table, daily');
    expect(system.saved, isEmpty);
    expect(screen.toasts.isEmpty, isTrue);
    expect(find.textContaining('Saving reads all of daily: Heavy, 60 GB to go through.', findRichText: true), findsOne);
    await tap(tester, press('Leave it'));
    expect(find.textContaining('reads all of', findRichText: true), findsNothing);
    await use(tester, 'Download the table, daily');
    await use(tester, 'Save');
    expect(system.asked, ['file daily.csv', 'file daily.csv']);
    expect(system.saved['/big.csv'], isNotEmpty);
    expect(screen.toasts.said, 'Saved as big.csv.');
    // Somebody knows it now.
    await use(tester, 'Copy the table, daily');
    expect(copied, ['a\n']);
  });

  testWidgets('saving can be stopped, goes on while somebody looks at another step, and says when it broke off', (tester) async {
    final system = useFakeSystem(choice: '/a.csv');
    var file = StreamController<List<int>>();
    final screen = Screen(answer: (asked) => answer(asked, csv: file.stream)), view = await showScreen(tester, screen);
    await use(tester, 'Download the table, daily');
    expect(press('Download the table, daily'), findsNothing);
    final signal = screen.door.asked.last.signal!;
    // As the door does it.
    unawaited(signal.over.then((_) => file.addError(const HttpException('closed'))));
    await use(tester, 'Stop saving the table, daily');
    expect(signal.isOver, isTrue);
    expect(screen.toasts.said, 'Nothing was saved.');
    expect(press('Download the table, daily'), findsOne);

    file = StreamController();
    await use(tester, 'Download the table, daily');
    view.again(() => screen.step = 'chart');
    await wait(tester);
    view.again(() => screen.step = 'daily');
    await wait(tester);
    expect(press('Stop saving the table, daily'), findsOne);
    file.add([97]);
    unawaited(file.close());
    await wait(tester);
    expect(system.saved['/a.csv'], [0xef, 0xbb, 0xbf, 97]);
    expect(screen.toasts.said, 'Saved as a.csv.');

    file = StreamController();
    await use(tester, 'Download the table, daily');
    file.addError(const Refusal('broke_off', 'It broke off'));
    await letGo(tester);
    expect(screen.toasts.said, 'It broke off.');
  });

  testWidgets('who closes the project stops what is saved, and nothing is said about it', (tester) async {
    useFakeSystem(choice: '/a.csv');
    final toasts = Toasts(), giving = Giving(toasts), file = StreamController<List<int>>();
    addTearDown(toasts.dispose);
    Signal? heard;
    unawaited(giving.save('x', 'a.csv', (signal, _) async => (heard = signal, file.stream).$2));
    await letGo(tester);
    expect([giving.isSaving('x'), heard!.isOver], [true, false]);
    giving.dispose();
    expect(heard!.isOver, isTrue);
    file.addError(const HttpException('closed'));
    await letGo(tester);
    expect(toasts.isEmpty, isTrue);
  });

  testWidgets('who closes a tab where something is saved hears it first, and the second time it stops', (tester) async {
    useFakeSystem(choice: '/home/me/a.csv');
    final toasts = Toasts(), giving = Giving(toasts), file = StreamController<List<int>>();
    addTearDown(toasts.dispose);
    addTearDown(giving.dispose);
    var shows = 0;
    Future<bool> leave() => giving.leave(() => shows++);
    expect(await leave(), isTrue);
    Signal? heard;
    unawaited(giving.save('x', 'a.csv', (signal, _) async => (heard = signal, file.stream).$2));
    await letGo(tester);
    expect(await leave(), isFalse);
    expect([shows, heard!.isOver], [1, false]);
    expect(toasts.said, 'a.csv is still being saved. To close the tab and stop that, click × again.');
    // It waits until the file that was begun is gone.
    bool? isLeft;
    unawaited(leave().then((left) => isLeft = left));
    await tester.pump();
    expect([heard!.isOver, isLeft], [true, null]);
    file.addError(const HttpException('closed'));
    await letGo(tester);
    expect(isLeft, isTrue);
  });

  testWidgets('who does not choose a place saves nothing, and nothing is said', (tester) async {
    useFakeSystem();
    final screen = Screen(answer: (asked) => answer(asked, csv: Uint8List(0)));
    await showScreen(tester, screen);
    final before = screen.door.asked.length;
    await use(tester, 'Download the table, daily');
    expect(screen.door.asked.length, before);
    expect(screen.toasts.isEmpty, isTrue);
  });

  testWidgets('the signs work with the keyboard and have names', (tester) async {
    final system = useFakeSystem(choice: '/p.png'), handle = tester.ensureSemantics();
    await showScreen(tester, Screen(step: 'chart', answer: (asked) => answer(asked, file: png)));
    expect(find.semantics.byLabel('Copy the picture, picture of chart'), findsOne);
    expect(find.semantics.byLabel('Download the picture, picture of chart'), findsOne);
    for (var i = 0; i < 40 && system.asked.isEmpty; i++) {
      await tester.sendKeyEvent(LogicalKeyboardKey.tab);
      await tester.pump();
      final now = FocusManager.instance.primaryFocus!.context!;
      if (find.descendant(of: press('Download the picture, picture of chart'), matching: find.byElementPredicate((one) => one == now)).evaluate().isEmpty) continue;
      await tester.sendKeyEvent(LogicalKeyboardKey.enter);
    }
    expect(system.asked, ['file chart-picture.png']);
    handle.dispose();
  });

  for (final (wide, name, search) in [
    (440.0, 'daily', ''), (440.0, 'a_name_that_is_much_longer_than_others', ''), (340.0, 'daily', 'east'), (340.0, 'a_name_that_is_much_longer_than_others', ''),
    for (final wide in [210.0, 230.0, 250.0, 270.0, 300.0]) ...[(wide, 'daily', ''), (wide, 'daily', 'east'), (wide, 'a_name_that_is_much_longer_than_others', '')],
  ]) {
    testWidgets('in a side of $wide pixels, nothing of the table $name lies on its signs', (tester) async {
      useFakeSystem();
      final state = having('daily', {'results': [result('rows', 'parquet', name: name), result('text', 'value', name: 'x')]}), toasts = Toasts(), giving = Giving(toasts);
      addTearDown(toasts.dispose);
      addTearDown(giving.dispose);
      final (server, _) = madeUp((asked) => asked.path.contains('/rows') ? rowsOf([('day', 'DATE'), ('cups', 'BIGINT')], [['2026-01-01', '4000'], ['2026-01-02', null]], all: 184000, fits: 1200) : usualAnswer(asked));
      await show(tester, Here(server: server, child: CanGive(giving: giving, child: Align(alignment: Alignment.topLeft, child: SizedBox(width: wide, child: Results(
        step: Seen.of(stepOf(state, 'daily'), times: '1', timesOfCode: 1), state: state, runThis: null, page: (_, _) => const SizedBox(),
      ))))));
      await wait(tester);
      if (search.isNotEmpty) {
        await tester.enterText(find.byType(EditableText).first, search);
        await wait(tester, 400);
      }
      await see(tester, 'side-${wide.round()}-${name.length}-${search.length}');
      final bar = tester.getRect(find.byType(SiftBar)), copy = tester.getRect(press('Copy the table, $name')), download = tester.getRect(press('Download the table, $name'));
      final field_ = tester.getRect(field('Search all columns')), many = tester.getRect(find.byType(OrNothing));
      expect(copy.right, lessThanOrEqualTo(download.left));
      expect(download.right, lessThanOrEqualTo(bar.right));
      // Whole or not at all.
      expect(many.width, wide > 400 ? greaterThan(80) : 0);
      if (many.width > 0) expect(many.right, lessThanOrEqualTo(copy.left));
      expect(field_.right, lessThanOrEqualTo(many.width == 0 ? copy.left : many.left), reason: '$field_ $many $copy');
      expect(tester.getRect(find.text(name).first).right, lessThanOrEqualTo(field_.left));
      expect(field_.width, greaterThanOrEqualTo(wide < 300 ? 70 : 100));
      expect(tester.takeException(), isNull);
    });
  }
}
