// The place of a page among the widgets. The program that shows it is made up here: the real one is
// tried on Windows (`viewer/try`).

import 'dart:async';

import 'package:cakrawala_app/parts/above.dart';
import 'package:cakrawala_app/parts/button.dart';
import 'package:cakrawala_app/parts/toast.dart';
import 'package:cakrawala_app/viewer/shown_page.dart';
import 'package:cakrawala_app/viewer/viewer.dart';
import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';
import 'package:flutter_test/flutter_test.dart';

import '../see.dart';

class MadeUp implements Viewer {
  MadeUp(this.page);
  final Uint8List page;
  final says = StreamController<String>();
  final heard = <String>[];
  Placed? at;

  @override
  Stream<String> get said => says.stream;
  @override
  void place(Placed placed) => at = placed;
  @override
  void show(bool isShown) => heard.add('show $isShown');
  @override
  void focus(String to) => heard.add('focus $to');
  @override
  void close() => heard.add('close');
}

class _At extends SingleChildLayoutDelegate {
  const _At(this.at);
  final Offset at;
  @override
  BoxConstraints getConstraintsForChild(BoxConstraints constraints) => constraints.loosen();
  @override
  Offset getPositionForChild(Size size, Size child) => at;
  @override
  bool shouldRelayout(_At old) => old.at != at;
}

void main() {
  final page = Uint8List.fromList([1, 2, 3]);
  late List<MadeUp> all;
  setUp(() => all = []);
  Viewer open(Uint8List page) {
    all.add(MadeUp(page));
    return all.last;
  }

  Place place(int left, int top, int right, int bottom) => (left: left, top: top, right: right, bottom: bottom);

  Future<void> say(WidgetTester tester, String line) async {
    all.last.says.add(line);
    await tester.pump();
    await tester.pump();
  }

  // Later timers of the widget must not outlive the test.
  Future<void> leave(WidgetTester tester) => tester.pumpWidget(const SizedBox());

  testWidgets('it starts with the widget, says where it is, and ends with it', (tester) async {
    await show(tester, Padding(padding: const EdgeInsets.fromLTRB(100, 50, 200, 80), child: ShownPage(page, name: 'report', open: open)), size: const Size(800, 600));
    expect(all.single.page, page);
    expect(find.byType(Working), findsOneWidget);
    // The app has 8 above everything and 16 on the other sides.
    expect(all.single.at, (frame: place(116, 58, 584, 504), page: place(116, 58, 584, 504), zoom: 1000));
    await say(tester, 'shown');
    expect(find.byType(Working), findsNothing);
    await leave(tester);
    expect(all.single.heard, ['close']);
  });

  testWidgets('a screen with finer points gets finer numbers', (tester) async {
    await show(tester, ShownPage(page, name: 'report', open: open), size: const Size(800, 600));
    tester.view.devicePixelRatio = 1.5;
    await tester.pump();
    final at = all.single.at!.page;
    expect((at.left, at.top, at.right, at.bottom), (24, 12, 776, 576));
    await leave(tester);
  });

  testWidgets('it follows what scrolls, and shows only what the surroundings let through', (tester) async {
    final scroll = ScrollController();
    addTearDown(scroll.dispose);
    await show(tester, SingleChildScrollView(
      controller: scroll,
      child: Column(children: [const SizedBox(height: 300), SizedBox(height: 400, child: RepaintBoundary(child: ShownPage(page, name: 'report', open: open))), const SizedBox(height: 2000)]),
    ), size: const Size(800, 600));
    expect(all.single.at, (frame: place(16, 308, 784, 584), page: place(16, 308, 784, 708), zoom: 1000));
    scroll.jumpTo(350);
    await tester.pump();
    expect(all.single.at, (frame: place(16, 8, 784, 358), page: place(16, -42, 784, 358), zoom: 1000));
    scroll.jumpTo(1500);
    await tester.pump();
    expect(all.single.at!.frame, place(0, 0, 0, 0));
    await leave(tester);
  });

  testWidgets('it is not there while something around it is not drawn, and grows with it', (tester) async {
    Widget around(bool isOff, double scale) => Offstage(offstage: isOff, child: Transform.scale(scale: scale, alignment: Alignment.topLeft, child: ShownPage(page, name: 'report', open: open)));
    await show(tester, around(true, 1), size: const Size(800, 600));
    expect(all.single.at!.frame, place(0, 0, 0, 0));
    await show(tester, around(false, 0.5), size: const Size(800, 600));
    expect(all.single.at, (frame: place(16, 8, 400, 296), page: place(16, 8, 400, 296), zoom: 500));
    await leave(tester);
  });

  testWidgets('it hides while something open is on it, and not for what is beside it', (tester) async {
    final onIt = FocusNode(), beside = FocusNode();
    addTearDown(onIt.dispose);
    addTearDown(beside.dispose);
    Widget one({bool isOnIt = false, bool isBeside = false}) {
      Widget open_(FocusNode opener, bool isOpen, Offset at) => Above(
        isOpen: isOpen, opener: opener, onAway: () {}, place: (_) => _At(at), above: (_) => const SizedBox(width: 100, height: 100),
        child: Focus(focusNode: opener, child: const SizedBox(width: 10, height: 10)),
      );
      return Column(children: [
        open_(onIt, isOnIt, const Offset(200, 300)), open_(beside, isBeside, const Offset(600, 300)),
        Expanded(child: Align(alignment: Alignment.centerLeft, child: SizedBox(width: 400, child: ShownPage(page, name: 'report', open: open)))),
      ]);
    }

    await show(tester, one(), size: const Size(800, 600));
    await show(tester, one(isBeside: true), size: const Size(800, 600));
    expect(all.single.heard, isEmpty);
    await show(tester, one(isBeside: true, isOnIt: true), size: const Size(800, 600));
    expect(all.single.heard, ['show false']);
    await show(tester, one(isBeside: true), size: const Size(800, 600));
    await tester.pump();
    expect(all.single.heard, ['show false', 'show true']);
    await leave(tester);
  });

  testWidgets('a toast hides it only while it is there, and what the page stands in does not', (tester) async {
    final toasts = Toasts();
    addTearDown(toasts.dispose);
    await show(tester, Over(child: Stack(children: [Positioned.fill(child: ShownPage(page, name: 'report', open: open)), Positioned.fill(child: Toast(toasts))])), size: const Size(800, 600));
    expect(all.single.heard, isEmpty);
    toasts.say('Saved');
    await tester.pump();
    expect(all.single.heard, ['show false']);
    toasts.close();
    await tester.pump();
    expect(all.single.heard, ['show false', 'show true']);
    await leave(tester);
  });

  testWidgets('it is not there while it is kept but not visible', (tester) async {
    Widget one(bool isVisible) => Visibility.maintain(visible: isVisible, child: ShownPage(page, name: 'report', open: open));
    await show(tester, one(false), size: const Size(800, 600));
    expect(all.single.at!.frame, place(0, 0, 0, 0));
    await show(tester, one(true), size: const Size(800, 600));
    expect(all.single.at!.frame, all.single.at!.page);
    await leave(tester);
  });

  testWidgets('another page gets another viewer, the same bytes keep it', (tester) async {
    Widget one(List<int> bytes) => ShownPage(Uint8List.fromList(bytes), name: 'report', open: open);
    await show(tester, one([1, 2]));
    await show(tester, one([1, 2]));
    expect(all.length, 1);
    await show(tester, one([1, 3]));
    expect(all.length, 2);
    expect(all.first.heard, ['close']);
    expect(all.last.at, isNotNull);
    await leave(tester);
  });

  testWidgets('the keyboard goes into the page and comes back', (tester) async {
    final before = FocusNode(), after = FocusNode();
    addTearDown(before.dispose);
    addTearDown(after.dispose);
    await show(tester, Column(children: [
      Button('before', focus: before, onPress: () {}),
      Expanded(child: ShownPage(page, name: 'report', open: open)),
      Button('after', focus: after, onPress: () {}),
    ]));
    await say(tester, 'shown');
    // Flutter gives up the focus when another window has the keyboard, and so does this.
    Future<void> into() async {
      await say(tester, 'focus');
      FocusManager.instance.primaryFocus?.unfocus();
      await tester.pump();
    }

    before.requestFocus();
    await tester.pump();
    await tester.sendKeyEvent(LogicalKeyboardKey.tab);
    await tester.pump();
    expect(all.single.heard, ['focus forward']);
    await into();
    await say(tester, 'leave forward');
    await say(tester, 'lost');
    expect(after.hasPrimaryFocus, isTrue);
    expect(all.single.heard, ['focus forward', 'focus app']);
    await tester.sendKeyDownEvent(LogicalKeyboardKey.shiftLeft);
    await tester.sendKeyEvent(LogicalKeyboardKey.tab);
    await tester.sendKeyUpEvent(LogicalKeyboardKey.shiftLeft);
    await tester.pump();
    expect(all.single.heard.last, 'focus back');
    await into();
    await say(tester, 'leave back');
    await say(tester, 'lost');
    expect(before.hasPrimaryFocus, isTrue);
    // Escape leaves the page but not its place.
    all.single.heard.clear();
    await into();
    await say(tester, 'leave escape');
    await say(tester, 'lost');
    expect(all.single.heard, ['focus app']);
    expect(before.hasPrimaryFocus || after.hasPrimaryFocus, isFalse);
    await tester.sendKeyEvent(LogicalKeyboardKey.tab);
    await tester.pump();
    expect(after.hasPrimaryFocus, isTrue);
    await leave(tester);
  });

  testWidgets('without WebView2 it says so and offers the browser', (tester) async {
    var opened = 0;
    await show(tester, ShownPage(page, name: 'report', open: open, onBrowser: () => opened++), size: const Size(700, 300));
    await say(tester, 'problem missing');
    expect(find.textContaining('WebView2'), findsOneWidget);
    expect(find.text('Show it again'), findsNothing);
    await see(tester, 'page-missing');
    await tester.tap(find.text('Open in the browser'));
    expect(opened, 1);
    expect(all.single.heard, ['close']);
    await leave(tester);
  });

  testWidgets('one that stops can be shown again', (tester) async {
    await show(tester, ShownPage(page, name: 'report', open: open), size: const Size(700, 300), theme: 'light');
    await say(tester, 'shown');
    await say(tester, 'ended');
    unawaited(all.single.says.close());
    await tester.pump();
    await tester.pump();
    expect(find.text('The page has stopped.'), findsOneWidget);
    expect(find.text('Open in the browser'), findsNothing);
    await see(tester, 'page-stopped');
    await tester.tap(find.text('Show it again'));
    await tester.pump();
    await tester.pump();
    expect(all.length, 2);
    expect(all.last.at, isNotNull);
    await leave(tester);
  });

  testWidgets('one that never comes is given up, and words of a stranger change nothing', (tester) async {
    await show(tester, ShownPage(page, name: 'report', open: open, onBrowser: () {}), size: const Size(420, 220));
    await say(tester, 'hello <b>there</b>');
    expect(find.byType(Working), findsOneWidget);
    await tester.pump(const Duration(seconds: 26));
    expect(find.text('This page took too long to open, so it was stopped. It may be too large, or its script never ends.'), findsOneWidget);
    expect(find.byType(Working), findsNothing);
    expect(find.text('Open in the browser'), findsOneWidget);
    await see(tester, 'page-late');
    expect(all.single.heard, ['close']);
    await leave(tester);
  });

  testWidgets('a problem that the viewer names is said at once', (tester) async {
    await show(tester, ShownPage(page, name: 'report', open: open));
    await say(tester, 'problem browser 3 80004005');
    expect(find.text('The page could not be shown here.'), findsOneWidget);
    expect(find.text('Show it again'), findsOneWidget);
    await leave(tester);
  });

  testWidgets('where there is no viewer yet, it says that the browser opens it', (tester) async {
    var opened = 0;
    await show(tester, ShownPage(page, name: 'report', open: (_) => null, onBrowser: () => opened++), size: const Size(700, 300));
    expect(find.text('This page opens in your browser.'), findsOneWidget);
    await see(tester, 'page-browser');
    await tester.tap(find.text('Open in the browser'));
    expect(opened, 1);
    // Without a way to the browser, it promises none.
    await show(tester, ShownPage(page, name: 'report', open: (_) => null));
    expect(find.textContaining('browser'), findsNothing);
  });
}
