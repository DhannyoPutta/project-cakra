// A table that is a result, as somebody uses it. The core is made up and sifts by itself.

import 'dart:async';

import 'package:cakrawala_app/core/door.dart';
import 'package:cakrawala_app/panel/sheet.dart';
import 'package:cakrawala_app/panel/sifting.dart';
import 'package:cakrawala_app/panel/table.dart';
import 'package:cakrawala_app/parts/calendar.dart';
import 'package:cakrawala_app/parts/field.dart';
import 'package:cakrawala_app/parts/press.dart';
import 'package:cakrawala_app/parts/scrolled.dart';
import 'package:cakrawala_app/parts/tag.dart';
import 'package:cakrawala_app/panel/sift.dart';
import 'package:flutter/gestures.dart';
import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';
import 'package:flutter_test/flutter_test.dart';

import '../made_up.dart';
import '../see.dart';
import 'screen.dart';

const columns = [('id', 'BIGINT'), ('day', 'DATE'), ('shop', 'VARCHAR'), ('visitors', 'BIGINT'), ('note', 'VARCHAR')];

/// As in the tests of the page: 600 visits in four shops, one of them without a name.
final visits = [
  for (var i = 0; i < 600; i++)
    ['${10001 + i}', '2026-0${1 + i % 6}-${10 + i % 19}', ['Harbour', 'Old Town', 'airport', null][i % 4], '${i * 1190000 % 6000000}', 'text $i'],
];

/// Sifts them as the core does.
Object? sifted(Asked asked, {List<(String, String)> columns = columns, required List<List<String?>> rows}) {
  if (asked.path.endsWith('/values')) {
    final at = columns.indexWhere((one) => one.$1 == (asked.body! as Json)['column']), many = <String?, int>{};
    for (final row in rows) {
      many[row[at]] = (many[row[at]] ?? 0) + 1;
    }
    return {'values': many.length > 50 ? null : [for (final MapEntry(:key, :value) in many.entries) [key, value]]};
  }
  final body = asked.body as Json?, sift = body?['sift'] as Json?;
  final from = body == null ? int.parse(Uri.parse(asked.path).queryParameters['from']!) : body['from'] as int;
  final most = body == null ? int.parse(Uri.parse(asked.path).queryParameters['most'] ?? '100') : body['most'] as int? ?? 100;
  int at(Object? name) => columns.indexWhere((one) => one.$1 == name);
  final search = (sift?['search'] as String? ?? '').toLowerCase();
  num? number(String? text) => num.tryParse(text ?? '');
  bool fits(List<String?> row) => row.any((one) => (one ?? '').toLowerCase().contains(search)) &&
      (sift?['filters'] as List? ?? const []).cast<Json>().every((filter) {
    final String? value = row[at(filter['column'])], from = filter['from'], to = filter['to'], has = filter['has'];
    final List? among = filter['among'];
    int compare(String end) => number(end) != null && number(value) != null ? number(value)!.compareTo(number(end)!) : (value ?? '').compareTo(end);
    return (among?.contains(value) ?? true) && (from == null || compare(from) >= 0) && (to == null || compare(to) <= 0) &&
        (has == null || (value ?? '').toLowerCase().contains(has.toLowerCase()));
  });
  final all = rows.where(fits).toList(), sort = sift?['sort'] as Json?;
  if (sort != null) {
    final i = at(sort['column']);
    all.sort((a, b) => (sort['down'] == true ? -1 : 1) * (number(a[i])?.compareTo(number(b[i]) ?? 0) ?? (a[i] ?? '').compareTo(b[i] ?? '')));
  }
  return rowsOf(columns, all.skip(from).take(most).toList(), hasMore: all.length > from + most, all: rows.length, fits: all.length);
}

Screen visitsScreen([FutureOr<Object?> Function(Asked asked)? answer]) => Screen(step: 'daily', answer: answer ?? (asked) => sifted(asked, rows: visits));

RenderSheet sheetOf(WidgetTester tester) => tester.renderObject(find.byType(Sheet));

/// The first words in a column, counted from 1.
List<String> column(WidgetTester tester, int at, [int most = 3]) {
  final words = tester.widget<Sheet>(find.byType(Sheet)).words;
  return [for (var row = 0; row < words.rows.length && row < most; row++) words.at(row, at - 1).toString()];
}

double placeOf(WidgetTester tester) =>
    tester.state<ScrollableState>(find.byWidgetPredicate((one) =>
        one is Scrollable && one.axisDirection == AxisDirection.down && one.controller != null).last).position.pixels;

void main() {
  testWidgets('a click on the name of a column sorts the whole table', (tester) async {
    final semantics = tester.ensureSemantics();
    String orderIn() => find.semantics.byLabel('Sort by visitors').evaluate().single.value;
    await showScreen(tester, visitsScreen());
    expect(says('600 rows, 5 columns'), findsOne);
    await tap(tester, press('Sort by visitors'));
    final sorted = visits.map((row) => int.parse(row[3]!)).toList()..sort();
    expect(column(tester, 4, 600).map((one) => int.parse(one.replaceAll(',', ''))), sorted.take(100));
    expect(orderIn(), 'smallest first');
    await tap(tester, press('Sort by visitors'));
    // The next rows go on in that order.
    await toKeys(tester);
    await tester.sendKeyEvent(LogicalKeyboardKey.end);
    await wait(tester);
    expect(column(tester, 4, 600).length, greaterThan(100));
    expect(column(tester, 4, 600).map((one) => int.parse(one.replaceAll(',', ''))), sorted.reversed.take(column(tester, 4, 600).length));
    // What stands above the rows stays in sight.
    final top = tester.getTopLeft(find.byType(Scrolled)).dy;
    expect(tester.getTopLeft(find.byType(SiftBar)).dy, top);
    expect(tester.getTopLeft(press('Sort by visitors')).dy, lessThan(top + 60));
    await tap(tester, press('Sort by visitors'));
    expect(column(tester, 4, 2), ['0', '1,190,000']);
    expect(orderIn(), '');
    semantics.dispose();
  });

  testWidgets('filters of several columns and the search work together', (tester) async {
    final screen = visitsScreen(), view = await showScreen(tester, screen);
    await tap(tester, press('Filter shop'));
    await tap(tester, find.text('All'));
    expect(says('0 of 600 rows'), findsOne);
    expect(says('No row fits.'), findsOne);
    await tap(tester, press('airport, 150'));
    await tap(tester, press('empty, 150'));
    expect(says('300 of 600 rows'), findsOne);
    expect(find.text('shop: airport, empty'), findsOne);
    await tester.sendKeyEvent(LogicalKeyboardKey.escape);
    await wait(tester);
    expect(tester.widget<Press>(press('Filter shop')).focus!.hasPrimaryFocus, true);

    await tap(tester, press('Filter visitors'));
    // The first field has the keyboard.
    tester.testTextInput.enterText('1,000,000');
    await wait(tester);
    final some = visits.where((row) => (row[2] == null || row[2] == 'airport') && int.parse(row[3]!) >= 1000000).length;
    expect(find.text('visitors: from 1,000,000'), findsOne);
    expect(says('$some of 600 rows'), findsOne);
    await tester.sendKeyEvent(LogicalKeyboardKey.escape);
    await wait(tester);
    await tap(tester, press('Filter day'));
    // What is only half there is no mistake of the table, and changes nothing yet.
    await tester.enterText(field('Up to'), '2026-0');
    await wait(tester, 400);
    expect(tester.widget<TextField>(field('Up to')).isWrong, true);
    expect(says('$some of 600 rows'), findsOne);
    await tester.enterText(field('Up to'), '2026-02');
    await wait(tester, 400);
    expect(tester.widget<TextField>(field('Up to')).isWrong, false);
    expect(says('$some of 600 rows'), findsNothing);
    await tester.sendKeyEvent(LogicalKeyboardKey.escape);
    await wait(tester);

    await tester.enterText(field('Search all columns'), 'AIRPORT');
    await wait(tester, 400);
    expect(column(tester, 3, 100).toSet(), {'airport'});
    // It stays while one looks at something else.
    final many = column(tester, 3, 600).length;
    view.again(() => screen.pick('Why'));
    await wait(tester);
    expect(find.byType(Sheet), findsNothing);
    view.again(() => screen.pick('Result'));
    await wait(tester);
    expect(column(tester, 3, 600).length, many);
    expect(tester.widget<TextField>(field('Search all columns')).value, 'AIRPORT');
    for (var left = 3; left > 0; left--) {
      expect(find.byType(Chip), findsExactly(left));
      await tap(tester, find.descendant(of: find.byType(Chip).first, matching: find.byType(Press)));
    }
    expect(says('150 of 600 rows'), findsOne);
  });

  testWidgets('the first and the last day are picked in a calendar', (tester) async {
    await showScreen(tester, visitsScreen(), size: const Size(1268, 760));
    await tap(tester, press('Filter day'));
    // It opens where the days of the column are.
    expect(find.text('January 2026'), findsOne);
    // The calendar stands beside the fields.
    expect(tester.getTopLeft(find.byType(Days)).dx, greaterThan(tester.getTopRight(field('From')).dx));
    await tap(tester, press('12 January 2026'));
    expect(find.text('day: from 2026-01-12'), findsOne);
    await tap(tester, press('14 January 2026'));
    expect(find.text('day: 2026-01-12 to 2026-01-14'), findsOne);
    expect([for (final one in ['From', 'Up to']) tester.widget<TextField>(field(one)).value], ['2026-01-12', '2026-01-14']);
    expect(column(tester, 2, 600).every((day) => day.compareTo('2026-01-12') >= 0 && day.compareTo('2026-01-14') <= 0), true);
    // A time that was typed stays when the other end is picked.
    await tester.enterText(field('Up to'), '2026-01-14 09:30');
    await wait(tester, 400);
    await tap(tester, press('11 January 2026'));
    expect([for (final one in ['From', 'Up to']) tester.widget<TextField>(field(one)).value], ['2026-01-11', '2026-01-14 09:30']);
    await tap(tester, find.text('Remove this filter'));
    expect(find.byType(Chip), findsNothing);
    expect(find.byType(FilterOf), findsNothing);
  });

  testWidgets('a column with too many values is filtered by a part of the text', (tester) async {
    await showScreen(tester, visitsScreen());
    await tester.tap(press('Filter note'));
    await tester.pump();
    await wait(tester);
    await tester.enterText(field('Text that it has'), 'Text 59');
    await wait(tester, 400);
    expect(says('11 of 600 rows'), findsOne);
  });

  testWidgets('names and values from a project are only text', (tester) async {
    const hostile = "<img src=x onerror='go()'>`x`\n<b>", own = [('a', 'BIGINT'), (hostile, 'VARCHAR')];
    await showScreen(tester, Screen(answer: (asked) => sifted(asked, columns: own, rows: [['1', hostile], ['2', 'other']])));
    await tap(tester, press('Sort by $hostile'));
    expect(column(tester, 2).first, contains("<img src=x onerror='go()'>`x`"));
    await tap(tester, press('Filter $hostile'));
    await tap(tester, press('other, 1'));
    expect(says('1 of 2 rows'), findsOne);
    expect(tester.takeException(), null);
  });

  testWidgets('the exact type of a column is under the pointer', (tester) async {
    // As the core sends it: the type of a structure can be very long.
    final long = 'STRUCT(${[for (var i = 0; i < 400; i++) 'field_$i DECIMAL(18,4)'].join(', ')})';
    final own = [('price', 'DECIMAL(10,2)'), ('all', long)];
    final mouse = await tester.createGesture(kind: PointerDeviceKind.mouse);
    await mouse.addPointer(location: Offset.zero);
    Future<List<String>> hintsAt(Finder over) async {
      await mouse.moveTo(tester.getCenter(over));
      await tester.pump(const Duration(milliseconds: 600));
      await tester.pump(const Duration(milliseconds: 600));
      final words = [for (final one in find.descendant(of: find.byType(Overlay), matching: find.byType(Text)).evaluate()) (one.widget as Text).data ?? ''];
      await mouse.moveTo(Offset.zero);
      for (var i = 0; i < 4; i++) {
        await tester.pump(const Duration(milliseconds: 300));
      }
      return words;
    }

    await showScreen(tester, Screen(answer: (asked) => sifted(asked, columns: own, rows: [['1.50', '{}'], ['2.00', '{}']])));
    expect(find.textContaining('DECIMAL(10,2)'), findsNothing);
    expect(await hintsAt(press('Sort by price')), contains('Sort by price\nDECIMAL(10,2)'));
    expect(await hintsAt(find.text('number').first), contains('DECIMAL(10,2)'));
    final cut = (await hintsAt(press('Sort by all'))).singleWhere((one) => one.contains('STRUCT'));
    expect(cut, endsWith('…'));
    expect(cut.length, lessThan(400));

    // Nobody sorts one row, but its columns have types too.
    await tester.pumpWidget(const SizedBox());
    await showScreen(tester, Screen(answer: (asked) => sifted(asked, columns: own, rows: [['1.50', '{}']])));
    expect(await hintsAt(find.text('price').first), contains('DECIMAL(10,2)'));
    expect(tester.takeException(), null);
  });

  group('a large table', () {
    const own = [('a', 'BIGINT'), ('b', 'VARCHAR')];
    const asks = {'asks': {'words': 'medium', 'grade': 'medium', 'work': '1.2 GB'}};
    final rows = [for (var i = 0; i < 300; i++) ['$i', 'x']];
    Object? careful(Asked asked) => asked.body is Json && (asked.body! as Json)['knows'] != true ? asks : sifted(asked, columns: own, rows: rows);

    testWidgets('says how heavy it is before all of it is read', (tester) async {
      final screen = Screen(answer: careful), view = await showScreen(tester, screen);
      await tap(tester, press('Sort by a'));
      expect(says('Sorting by a reads all of daily: Medium, 1.2 GB.'), findsOne);
      // Nothing happened yet, and it can stay like that.
      expect(column(tester, 1, 2), ['0', '1']);
      await tap(tester, find.text('Leave it'));
      expect(find.byType(AskFirst), findsNothing);
      // To list the values, they are read too.
      await tap(tester, press('Filter b'));
      expect(says('Filtering by b reads all of daily: Medium, 1.2 GB.'), findsOne);
      expect(find.byType(FilterOf), findsNothing);
      await tap(tester, find.text('Filter'));
      // After a yes, it goes on where it was.
      expect(find.byType(FilterOf), findsOne);
      expect(press('x, 300'), findsOne);
      await tester.sendKeyEvent(LogicalKeyboardKey.escape);
      await wait(tester);
      // It asks only once for a table, also after a look at something else.
      view.again(() => screen.pick('Why'));
      await wait(tester);
      view.again(() => screen.pick('Result'));
      await wait(tester);
      await tap(tester, press('Sort by a'));
      await tap(tester, press('Sort by a'));
      expect(column(tester, 1, 2), ['299', '298']);
      expect(find.byType(AskFirst), findsNothing);
    });

    testWidgets('says it in sight further down too, and why no more rows come', (tester) async {
      await showScreen(tester, Screen(answer: (asked) => asked.path.contains('from=100') ? throw const Refusal('no', 'No more') : careful(asked)));
      await toKeys(tester);
      await tester.sendKeyEvent(LogicalKeyboardKey.pageDown);
      await wait(tester);
      await tap(tester, press('Sort by a'));
      final box = tester.getRect(find.byType(Scrolled));
      expect(box.contains(tester.getCenter(find.text('Leave it'))), true);
      await tap(tester, find.text('Leave it'));
      await toKeys(tester);
      await tester.sendKeyEvent(LogicalKeyboardKey.end);
      await wait(tester);
      expect(box.contains(tester.getCenter(find.text('No more.'))), true);
    });
  });

  testWidgets('a late answer never takes the place of what was asked last', (tester) async {
    final late = Completer<Object?>();
    Asked? first;
    await showScreen(tester, visitsScreen((asked) {
      if (asked.body == null || first != null) return sifted(asked, rows: visits);
      first = asked;
      return late.future;
    }));
    await tester.tap(press('Sort by visitors'));
    await tester.pump();
    await tap(tester, press('Sort by visitors'));
    final before = column(tester, 4);
    expect(first!.signal!.isOver, true);
    late.complete(sifted(first!, rows: visits));
    await wait(tester);
    expect(column(tester, 4), before);
  });

  testWidgets('what takes long can be stopped, the next rows too', (tester) async {
    Asked? last;
    var isSlow = true;
    await showScreen(tester, visitsScreen((asked) {
      last = asked;
      return asked.body is Json && isSlow ? Completer<Object?>().future : sifted(asked, rows: visits);
    }));
    await tap(tester, press('Sort by visitors'));
    await wait(tester, 800);
    expect(says('Reading all rows…'), findsOne);
    await tap(tester, find.text('Stop'));
    expect(says('600 rows, 5 columns'), findsOne);
    expect(last!.signal!.isOver, true);
    expect(column(tester, 1, 1), ['10001']);
    isSlow = false;
    await tap(tester, press('Sort by visitors'));
    isSlow = true;
    await toKeys(tester);
    await tester.sendKeyEvent(LogicalKeyboardKey.end);
    await wait(tester);
    await wait(tester, 800);
    expect((last!.body! as Json)['from'], 100);
    await tap(tester, find.text('Stop'));
    expect(last!.signal!.isOver, true);
    expect(says('600 rows, 5 columns'), findsOne);
  });

  testWidgets('cells are marked with the mouse and copied as they are', (tester) async {
    String? copied;
    tester.binding.defaultBinaryMessenger.setMockMethodCallHandler(SystemChannels.platform, (call) async {
      if (call.method == 'Clipboard.setData') copied = (call.arguments as Map)['text'] as String;
      return null;
    });
    addTearDown(() => tester.binding.defaultBinaryMessenger.setMockMethodCallHandler(SystemChannels.platform, null));
    await showScreen(tester, visitsScreen());
    final sheet = sheetOf(tester), box = tester.getRect(find.byType(Sheet));
    // From the lower end, because what is above the first row belongs to it too.
    Offset at(int row, int column) {
      for (var x = box.left; x < box.right; x += 4) {
        for (var y = box.top + 400; y > box.top; y -= 4) {
          if (sheet.cellAt(Offset(x, y)) == (row: row, column: column)) return Offset(x + 6, y - 6);
        }
      }
      return fail('there is no such cell');
    }

    final gesture = await tester.startGesture(at(0, 2), kind: PointerDeviceKind.mouse);
    await gesture.moveTo(at(1, 3));
    await gesture.up();
    await wait(tester);
    await tester.sendKeyDownEvent(LogicalKeyboardKey.controlLeft);
    await tester.sendKeyEvent(LogicalKeyboardKey.keyC);
    await tester.sendKeyUpEvent(LogicalKeyboardKey.controlLeft);
    // Without the signs that only make numbers easier to read.
    expect(copied, 'Harbour\t0\nOld Town\t1190000');
  });

  testWidgets('rows that change below keep the place where somebody reads', (tester) async {
    final screen = visitsScreen(), view = await showScreen(tester, screen);
    await toKeys(tester);
    await tester.sendKeyEvent(LogicalKeyboardKey.pageDown);
    await wait(tester);
    final before = placeOf(tester);
    expect(before, greaterThan(0));
    view.again(() => screen.times += 1);
    await wait(tester);
    expect(placeOf(tester), before);
  });

  testWidgets('a table with many rows and columns is as quick as a small one', (tester) async {
    Future<Duration> scroll(int rows, int columns) async {
      final own = [for (var i = 0; i < columns; i++) ('column $i', i.isEven ? 'BIGINT' : 'VARCHAR')];
      final all = [for (var i = 0; i < rows; i++) [for (var j = 0; j < columns; j++) '${i * j * 7919}']];
      final screen = Screen(answer: (_) => rowsOf(own, all));
      await showScreen(tester, screen);
      final position = tester.state<ScrollableState>(find.descendant(of: find.byType(Scrolled).last, matching: find.byType(Scrollable)).last).position;
      final watch = Stopwatch()..start();
      for (var i = 1; i <= 60; i++) {
        position.jumpTo(i * position.maxScrollExtent / 61);
        await tester.pump(const Duration(milliseconds: 16));
      }
      final each = watch.elapsed ~/ 60;
      debugPrint('$rows rows, $columns columns: ${each.inMicroseconds / 1000} ms for a frame');
      await tester.pumpWidget(const SizedBox());
      return each;
    }

    await scroll(200, 12);
    final small = await scroll(200, 12), large = await scroll(20000, 60);
    // A computer that is busy is slow with both.
    expect(large.inMicroseconds, lessThan(4 * small.inMicroseconds + 4000));
  });

  testWidgets('a plain grid stands where one puts it, with all of its rows', (tester) async {
    await show(tester, Align(alignment: Alignment.topLeft,
        child: SizedBox(width: 300, child: TableGrid(Rows(rowsOf(columns, visits.take(30).toList(), moreColumns: 2))))));
    expect(says('2 more columns not shown.'), findsOne);
    expect(column(tester, 1, 40).length, 30);
    // Its rows are 27 high, below the names and the sentence.
    expect(tester.getSize(find.byType(TableGrid)).height, inInclusiveRange(30 * 27 + 40, 30 * 27 + 90));
    expect(find.byType(SiftBar), findsNothing);
  });
}
