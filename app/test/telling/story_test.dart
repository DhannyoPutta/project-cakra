import 'dart:async';
import 'dart:convert';

import 'package:cakrawala_app/code/edits.dart';
import 'package:cakrawala_app/core/door.dart';
import 'package:cakrawala_app/equations/equation.dart';
import 'package:cakrawala_app/state.dart' hide Standing;
import 'package:cakrawala_app/story/story.dart';
import 'package:cakrawala_app/story/story_text.dart';
import 'package:flutter/gestures.dart';
import 'package:flutter/rendering.dart';
import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';
import 'package:flutter_test/flutter_test.dart';

import '../see.dart';
import '../system/fake.dart';
import 'around.dart';
import 'told.dart';

/// The tab, with a core that keeps what it gets.
class Tab {
  Tab([this.text]) {
    core.answer = (path, body) => switch (path) {
      '/steps/daily/story' when body != null => _save(body as Json),
      '/steps/daily/story' when text != null => {'file': 'stories/daily.md', 'text': text, 'version': 'v$version', 'why': null},
      '/steps/daily/story/pictures' => {'path': 'pictures/daily-1.png'},
      _ => null,
    };
  }
  final core = Told(), system = useFakeSystem(), saved = <String>[];
  String? text;
  int version = 1;
  late final edits = Edits(core.server, 'story');
  Project state = Told.state();
  Edit get edit => edits.of('daily');

  Json _save(Json body) {
    if (body['before'] != 'v$version' && version > 1 && text != body['text']) return {'version': null, 'now': {'text': text, 'version': 'v$version'}};
    text = body['text'];
    saved.add(text!);
    return {'version': 'v${++version}'};
  }

  Future<void> show_(WidgetTester tester, {Size size = const Size(760, 900), String theme = 'dark'}) => put(
    tester, core, Story(step: 'daily', state: state, edits: edits, version: '$version', parts: parts),
    size: size, theme: theme, scrolls: false,
  );
}

StoryText textOf(WidgetTester tester) => tester.widget<EditableText>(find.byType(EditableText)).controller as StoryText;
RenderEditable field(WidgetTester tester) => tester.state<EditableTextState>(find.byType(EditableText)).renderEditable;

/// The letters that show, without those that take no room.
String shown(WidgetTester tester) {
  final all = StringBuffer();
  textOf(tester).buildTextSpan(context: tester.element(find.byType(EditableText)), withComposing: false).visitChildren((span) {
    if (span is TextSpan && span.text != null && (span.style?.fontSize ?? 1) > 0.01) all.write(span.text);
    if (span is WidgetSpan) all.write('[]');
    return true;
  });
  return '$all';
}

void main() {
  testWidgets('a story looks as it will be, and is all there', (tester) async {
    final hold = tester.ensureSemantics(), tab = Tab();
    await tab.show_(tester, size: const Size(760, 1800));
    await tester.runAsync(() async => precacheImage(MemoryImage(await tab.core.bytes('/api/at/1/stories/pictures/tiles.png')), tester.element(find.byType(EditableText))));
    await settle(tester);
    expect(tester.widget<EditableText>(find.byType(EditableText)).controller.text, contains('# Cups of each day'));
    final render = field(tester), text = textOf(tester).text;
    expect(render.text!.toPlainText().length, text.length);
    /// From the middle of one line to the middle of the next, which is 22.4 on the page.
    double from(String one, String two) => render.getLocalRectForCaret(TextPosition(offset: text.indexOf(two))).center.dy - render.getLocalRectForCaret(TextPosition(offset: text.indexOf(one))).center.dy;
    expect(from('- Coffee', '1. Look'), closeTo(4 * 22.4, 2));
    // The equation is 73.6 high, and there is an empty line before and after it.
    expect(from('The average', '```card') - from(r'$$', '```card'), closeTo(22.4 * 1.5 + 73.6 / 2, 3));
    expect(from('```\n\n---', 'The end'), closeTo(10 + 22.4 * 3.5, 4));
    await see(tester, 'story');
    await tab.show_(tester, size: const Size(760, 1800), theme: 'light');
    await see(tester, 'story-light');
    hold.dispose();
  });

  testWidgets('the marks show only where one works', (tester) async {
    final hold = tester.ensureSemantics(), tab = Tab('# Sum\n\nIt is *all* of {total} cups, `code` and [here](https://example.org/a).');
    await tab.show_(tester);
    expect(shown(tester), 'Sum\n\nIt is all of [] cups, code and here.');
    await at(tester, 'all');
    expect(shown(tester), 'Sum\n\nIt is *all* of [] cups, code and here.');
    await at(tester, 'Sum');
    expect(shown(tester), '# Sum\n\nIt is all of [] cups, code and here.');
    await at(tester, 'here');
    expect(shown(tester), contains('[here](https://example.org/a)'));
    await at(tester, '{total}');
    expect(shown(tester), contains('{total}'));
    await see(tester, 'story-value');
    expect(tab.core.sent.where((one) => one.path.endsWith('/story')), isEmpty);
    hold.dispose();
  });

  testWidgets('a line ends where it ends now, also before it is drawn', (tester) async {
    final tab = Tab('One\n\nTwo {total} cups\nThree');
    await tab.show_(tester);
    await at(tester, 'One');
    final all = textOf(tester);
    void type(String letter) => tester.testTextInput.updateEditingValue(TextEditingValue(
      text: all.text.replaceRange(all.selection.start, all.selection.end, letter), selection: TextSelection.collapsed(offset: all.selection.start + letter.length),
    ));
    all.selection = const TextSelection.collapsed(offset: 3);
    await settle(tester);
    type('s');
    await tester.sendKeyEvent(LogicalKeyboardKey.end);
    expect(all.selection.extentOffset, 4);
    await settle(tester);
    // The value shows again as soon as the cursor is not in it, so there is one more thing in the text.
    await at(tester, '{total}');
    all.selection = TextSelection.collapsed(offset: all.text.indexOf('{total}'));
    await tester.sendKeyEvent(LogicalKeyboardKey.arrowLeft);
    type('x');
    await tester.sendKeyEvent(LogicalKeyboardKey.end);
    expect(all.selection.extentOffset, all.text.indexOf('\nThree'));
    await tester.sendKeyEvent(LogicalKeyboardKey.arrowDown);
    expect(all.selection.extentOffset, all.text.length);
    type('!');
    await tester.sendKeyEvent(LogicalKeyboardKey.home);
    expect(all.selection.extentOffset, all.text.indexOf('Three'));
    await settle(tester);
    expect(tester.takeException(), null);
  }, variant: TargetPlatformVariant.only(TargetPlatform.linux));

  testWidgets('one sees what it looks like while one writes, and Ctrl-Z takes back one click', (tester) async {
    final hold = tester.ensureSemantics(), tab = Tab('');
    await tab.show_(tester);
    expect(wordsIn(tester), contains('What does this step do, and why? Write it here.'));
    await see(tester, 'story-empty');
    await tester.tap(find.byType(EditableText));
    await write(tester, '# Sum\n\nIt is *all* of ');
    expect(shown(tester), 'Sum\n\nIt is all of ');
    expect(wordsIn(tester), isNot(contains('What does this step do')));
    await tap(tester, press('Value'));
    await see(tester, 'story-values');
    await tap(tester, find.bySemanticsLabel('total 4918'));
    expect(textOf(tester).text, '# Sum\n\nIt is *all* of {total}');
    // The cursor is behind it, so its letters show.
    expect(shown(tester), endsWith('{total}'));
    await write(tester, ' cups');
    expect(shown(tester), endsWith('[] cups'));
    await tester.pump(quiet);
    await settle(tester);
    expect(tab.saved.last, '# Sum\n\nIt is *all* of {total} cups');

    await key(tester, LogicalKeyboardKey.keyB, isCtrl: true);
    expect(shown(tester), endsWith('[] **cups**'));
    // Another tab, and back.
    await put(tester, tab.core, const SizedBox());
    expect(tab.saved.last, endsWith('**cups**'));
    await tab.show_(tester);
    expect(shown(tester), endsWith('[] cups'));
    await focus(tester);
    await key(tester, LogicalKeyboardKey.keyZ, isCtrl: true);
    expect(textOf(tester).text, '# Sum\n\nIt is *all* of {total} cups');
    await key(tester, LogicalKeyboardKey.keyZ, isCtrl: true, isShift: true);
    expect(textOf(tester).text, endsWith('**cups**'));
    await tester.pump(quiet);
    hold.dispose();
  });

  testWidgets('Enter and Tab go on with a list, and else they do as always', (tester) async {
    final hold = tester.ensureSemantics(), tab = Tab('- One');
    await tab.show_(tester);
    await focus(tester);
    textOf(tester).selection = const TextSelection.collapsed(offset: 5);
    await key(tester, LogicalKeyboardKey.enter);
    expect(textOf(tester).text, '- One\n- ');
    await key(tester, LogicalKeyboardKey.tab);
    expect(textOf(tester).text, '- One\n  - ');
    await key(tester, LogicalKeyboardKey.tab, isShift: true);
    await key(tester, LogicalKeyboardKey.enter);
    expect(textOf(tester).text, '- One\n');
    // Out of the text with the keyboard.
    await key(tester, LogicalKeyboardKey.tab);
    expect(tester.widget<EditableText>(find.byType(EditableText)).focusNode.hasFocus, false);
    await tester.pump(quiet);
    hold.dispose();
  });

  testWidgets('a click and the arrow keys open the text of an equation, and a wrong card tells how', (tester) async {
    final hold = tester.ensureSemantics(), tab = Tab('One.\n\n\$\$a^2\$\$\n\nTwo.\n\n```card\nvalue = "totl"\n```\n');
    await tab.show_(tester);
    const equation = r'$$a^2$$';
    expect(shown(tester), isNot(contains(equation)));
    await tester.tap(find.byType(Equation));
    await settle(tester);
    expect(shown(tester), contains(equation));
    // What comes of it stays below what one writes.
    expect(find.byType(Equation), findsOneWidget);
    await see(tester, 'story-equation');
    await tester.tapAt(field(tester).localToGlobal(const Offset(20, 10)));
    await settle(tester);
    expect(shown(tester), isNot(contains(equation)));
    for (var i = 0; i < 2; i++) {
      await key(tester, LogicalKeyboardKey.arrowDown);
    }
    expect(shown(tester), contains(equation));
    for (var i = 0; i < 2; i++) {
      await key(tester, LogicalKeyboardKey.arrowDown);
    }
    expect(shown(tester), isNot(contains(equation)));
    for (var i = 0; i < 2; i++) {
      await key(tester, LogicalKeyboardKey.arrowUp);
    }
    expect(shown(tester), contains(equation));
    expect(wordsIn(tester), contains('there is no step totl. Did you mean total?'));
    await see(tester, 'story-wrong');
    await tester.tap(find.text('Click here to see its text, and correct it there.'));
    await settle(tester);
    expect(shown(tester), contains('value = "totl"'));
    await see(tester, 'story-wrong-open');
    hold.dispose();
  });

  testWidgets('the arrow keys go over a chart, and a press on it is not for the text', (tester) async {
    final hold = tester.ensureSemantics(), tab = Tab('One.\n\n```card\n$cups```\n\nTwo.');
    await tab.show_(tester);
    await tester.tapAt(field(tester).localToGlobal(const Offset(20, 10)));
    await settle(tester);
    final before = textOf(tester).selection;
    await tester.tap(find.text('chart of Cups'));
    await settle(tester);
    expect([textOf(tester).selection, shown(tester)], [before, 'One.\n\n[]\n\nTwo.']);
    for (var i = 0; i < 2; i++) {
      await key(tester, LogicalKeyboardKey.arrowDown);
    }
    expect(textOf(tester).selection.extentOffset, textOf(tester).text.indexOf('\n\nTwo') + 1);
    for (var i = 0; i < 2; i++) {
      await key(tester, LogicalKeyboardKey.arrowUp);
    }
    expect(textOf(tester).selection.extentOffset, 0);
    expect(shown(tester), 'One.\n\n[]\n\nTwo.');
    hold.dispose();
  });

  testWidgets('a chart is made, changed and deleted without its text', (tester) async {
    final hold = tester.ensureSemantics(), tab = Tab('Before.\n');
    final old = tab.core.answer!;
    tab.core.answer = (path, body) => path == '/stories/card' ? {'text': ((body! as Json)['shows'] as Json)['title'] == 'Cups' ? cups : cups.replaceAll('Cups', 'Cups sold')} : old(path, body);
    await tab.show_(tester);
    await tap(tester, press('Chart'));
    tester.testTextInput.enterText('Cups');
    await settle(tester);
    // What is not done yet stays while another tab shows.
    await put(tester, tab.core, const SizedBox());
    await tab.show_(tester);
    expect(find.text('Cups'), findsWidgets);
    await tap(tester, press('+ Line, bars, points or band'));
    await see(tester, 'story-form');
    await tap(tester, press('Add card'));
    await tester.pump(const Duration(milliseconds: 400));
    await settle(tester);
    expect(textOf(tester).text, 'Before.\n\n```card\n$cups```\n\n');
    expect(wordsIn(tester), contains('chart of Cups'));

    await tap(tester, dots('the card Cups'));
    await tap(tester, press('Change'));
    tester.testTextInput.enterText('Cups sold');
    await settle(tester);
    await tap(tester, press('Save card'));
    await tester.pump(const Duration(milliseconds: 400));
    await settle(tester);
    expect(textOf(tester).text, 'Before.\n\n```card\n${cups.replaceAll('Cups', 'Cups sold')}```\n\n');

    await tap(tester, dots('the card Cups sold'));
    await tap(tester, press('Delete'));
    expect(wordsIn(tester), contains('Delete this card?'));
    await tap(tester, press('Delete').last);
    expect(textOf(tester).text.trim(), 'Before.');
    await tester.pump(quiet);
    await settle(tester);
    expect(tab.saved.last.trim(), 'Before.');
    // Each of the three goes back alone.
    await focus(tester);
    await key(tester, LogicalKeyboardKey.keyZ, isCtrl: true);
    expect(textOf(tester).text, contains('Cups sold'));
    await tester.pump(quiet);
    hold.dispose();
  });

  testWidgets('Ctrl and a click open a page, and a click alone does not', (tester) async {
    final hold = tester.ensureSemantics(), tab = Tab('First.\n\nSee [the page](https://example.org/a) and [this](javascript:x).');
    await tab.show_(tester);
    Offset on(String words) => middleOf(tester, words);
    await tester.sendKeyDownEvent(LogicalKeyboardKey.controlLeft);
    await tester.tapAt(on('this'));
    await tester.tapAt(on('the page'));
    await settle(tester);
    await tester.sendKeyUpEvent(LogicalKeyboardKey.controlLeft);
    expect(tab.system.asked, ['address https://example.org/a']);
    // The cursor stayed where it was.
    expect(shown(tester), isNot(contains('(https')));
    await tester.pump(const Duration(seconds: 1));
    await tester.tapAt(on('the page'));
    await settle(tester);
    expect(tab.system.asked.length, 1);
    expect(shown(tester), contains('(https'));
    hold.dispose();
  });

  testWidgets('a link that the system does not open says why, until the text changes', (tester) async {
    final hold = tester.ensureSemantics(), tab = Tab('First.\n\nSee [the page](http://example.org/a).')..system.problem = const Refusal('bad_address', 'Only addresses that begin with https:// can be opened');
    await tab.show_(tester);
    await tester.sendKeyDownEvent(LogicalKeyboardKey.controlLeft);
    await tester.tapAt(middleOf(tester, 'the page'));
    await settle(tester);
    await tester.sendKeyUpEvent(LogicalKeyboardKey.controlLeft);
    expect(wordsIn(tester), contains('Only addresses that begin with https:// can be opened.'));
    await tester.pump(const Duration(seconds: 1));
    await focus(tester);
    await key(tester, LogicalKeyboardKey.keyB, isCtrl: true);
    expect(wordsIn(tester), isNot(contains('Only addresses')));
    await tester.pump(quiet);
    hold.dispose();
  });

  testWidgets('a picture that somebody drags here goes where it was let go', (tester) async {
    final hold = tester.ensureSemantics(), tab = Tab('One.\n\nTwo.');
    await tab.show_(tester);
    void drop(Offset at, List<Uint8List> Function() files) => tab.system.drops.add((at: at, pictures: () async => files()));
    drop(middleOf(tester, 'One'), () => [picture]);
    await settle(tester);
    expect(textOf(tester).text.indexOf('![](pictures/daily-1.png)'), lessThan(textOf(tester).text.indexOf('Two.')));
    drop(middleOf(tester, 'Two'), () => throw const Refusal('no_picture', 'notes.txt is no picture. It can be a PNG, JPEG, GIF or WebP file'));
    await settle(tester);
    expect(wordsIn(tester), contains('notes.txt is no picture. It can be a PNG, JPEG, GIF or WebP file.'));
    // Next to the text, it is for somebody else.
    var isRead = false;
    drop(tester.getCenter(press('Heading')), () {
      isRead = true;
      return [picture];
    });
    await tap(tester, press('Chart'));
    drop(const Offset(300, 400), () {
      isRead = true;
      return [picture];
    });
    await settle(tester);
    expect(isRead, false);
    await tester.pump(quiet);
    hold.dispose();
  });

  testWidgets('a link says what opens it when the pointer rests on it', (tester) async {
    final hold = tester.ensureSemantics(), tab = Tab('See [the page](https://example.org/a).');
    await tab.show_(tester);
    final hand = await tester.createGesture(kind: PointerDeviceKind.mouse);
    await hand.addPointer(location: Offset.zero);
    await hand.moveTo(middleOf(tester, 'the page'));
    await tester.pump(const Duration(milliseconds: 600));
    await tester.pump(const Duration(milliseconds: 600));
    await tester.pumpAndSettle();
    expect(find.text('Ctrl-click opens https://example.org/a'), findsOneWidget);
    await see(tester, 'story-link');
    await hand.moveTo(const Offset(500, 500));
    await tester.pumpAndSettle();
    expect(find.text('Ctrl-click opens https://example.org/a'), findsNothing);
    await hand.removePointer();
    hold.dispose();
  });

  testWidgets('a picture that is pasted or chosen is a file of the project', (tester) async {
    final hold = tester.ensureSemantics(), tab = Tab('Look:\n');
    tester.binding.defaultBinaryMessenger.setMockMethodCallHandler(SystemChannels.platform, (call) async => call.method == 'Clipboard.hasStrings' ? {'value': false} : null);
    await tab.show_(tester);
    await focus(tester);
    tab.system.picture = picture;
    await key(tester, LogicalKeyboardKey.keyV, isCtrl: true);
    expect(textOf(tester).text, contains('![](pictures/daily-1.png)'));
    tab.system.pictures = [Uint8List.fromList(utf8.encode('<script>'))];
    await tap(tester, press('Picture'));
    expect(wordsIn(tester), contains('Only pictures can go into a story.'));
    await see(tester, 'story-refused');
    // One that is saved while another tab shows goes to the end.
    await tester.pump(quiet);
    final state = tester.state<StoryWritingState>(find.byType(StoryWriting)), saving = state.takePictures([picture]);
    await put(tester, tab.core, const SizedBox());
    await saving;
    await tester.pump(quiet);
    await settle(tester);
    expect('![](pictures/daily-1.png)'.allMatches(tab.saved.last).length, 2);
    hold.dispose();
  });

  testWidgets('what somebody else writes shows, and never replaces what was typed', (tester) async {
    final hold = tester.ensureSemantics(), tab = Tab('One.\n');
    await tab.show_(tester);
    await focus(tester);
    textOf(tester).selection = const TextSelection.collapsed(offset: 4);
    Future<void> outside(String text) async {
      tab
        ..text = text
        ..version += 1;
      await tab.show_(tester);
    }

    await outside('Zero.\nOne.\n');
    expect(textOf(tester).text, 'Zero.\nOne.\n');
    expect(textOf(tester).selection.extentOffset, 10);
    // Deleting all of it deletes the file.
    await tester.enterText(find.byType(EditableText), '');
    await tester.pump(quiet);
    await settle(tester);
    expect(tab.saved.last, '');
    await tab.show_(tester);

    await write(tester, 'Mine.');
    await outside('Theirs.\nBoth');
    expect(wordsIn(tester), contains('stories/daily.md was also changed outside of the board. Which one should stay?'));
    await see(tester, 'story-choice');
    await tap(tester, press('Keep this one').last);
    expect(textOf(tester).text, 'Theirs.\nBoth');
    expect(wordsIn(tester), contains('Kept the version from the file.'));
    await see(tester, 'story-kept');
    await tap(tester, press('Take the other one instead'));
    expect(textOf(tester).text, 'Mine.');
    hold.dispose();
  });

  testWidgets('why it is not saved is said, and nothing is lost', (tester) async {
    final hold = tester.ensureSemantics(), tab = Tab('One.');
    final old = tab.core.answer!;
    tab.core.answer = (path, body) => path == '/steps/daily/story' && body != null ? throw const Refusal('full', 'the disk is full') : old(path, body);
    await tab.show_(tester);
    await focus(tester);
    await write(tester, 'New. ');
    await tester.pump(quiet);
    await settle(tester);
    expect(wordsIn(tester), contains('Not saved. the disk is full.'));
    expect(textOf(tester).text, contains('New.'));
    await see(tester, 'story-trouble');
    await put(tester, tab.core, const SizedBox());
    tab.edits.dispose();
    hold.dispose();
  });

  testWidgets('an earlier run has the story that it had, and one can only read it', (tester) async {
    final hold = tester.ensureSemantics(), tab = Tab('As it *was*.');
    Future<void> told() => put(tester, tab.core, ToldStory(key: UniqueKey(), step: 'daily', state: tab.state, parts: parts), size: const Size(760, 300), scrolls: false);
    await told();
    await tester.tap(find.byType(EditableText));
    await settle(tester);
    expect(shown(tester), 'As it was.');
    expect(press('Heading'), findsNothing);
    expect(tester.widget<EditableText>(find.byType(EditableText)).readOnly, true);
    tab.text = '';
    await told();
    expect(wordsIn(tester), contains('This step had no story in this run.'));
    hold.dispose();
  });

  testWidgets('what comes late above does not move the line that one reads, also after another tab', (tester) async {
    final card = '```card\ntitle = "Cups"\n```', tab = Tab('$card\n\n${[for (var i = 1; i < 90; i++) 'Line $i.'].join('\n\n')}');
    final old = tab.core.answer!;
    var late_ = Completer<void>();
    tab.core.answer = (path, body) async {
      if (path != '/stories/cards') return old(path, body);
      await late_.future;
      return {'cards': [{'title': 'Cups', 'value': 'total', 'note': 'in all'}]};
    };
    Future<double> come() async {
      late_.complete();
      await settle(tester);
      expect(find.text('Cups'), findsOneWidget);
      return middleOf(tester, 'Line 40.').dy;
    }
    await tab.show_(tester);
    final way = tester.widget<SingleChildScrollView>(find.byType(SingleChildScrollView)).controller!..jumpTo(1500);
    await settle(tester);
    final before = middleOf(tester, 'Line 40.').dy;
    expect(await come(), closeTo(before, 1));
    // The end is the hardest: there is less to scroll at first.
    way.jumpTo(way.position.maxScrollExtent);
    await settle(tester);
    final atEnd = middleOf(tester, 'Line 40.').dy;
    await put(tester, tab.core, const SizedBox());
    late_ = Completer();
    await tab.show_(tester);
    expect(await come(), closeTo(atEnd, 1));
  });

  testWidgets('the cursor alone does not set all of the text again, and another inset in the same place shows', (tester) async {
    final hold = tester.ensureSemantics(), tab = Tab('First line.\n\n**{total}** and `code`.\n\n\$\$a\$\$\n\n---\n\nLast line.');
    await tab.show_(tester);
    await at(tester, 'First');
    final before = field(tester).text!;
    await at(tester, 'Last');
    expect(field(tester).text!.compareTo(before).index, lessThan(RenderComparison.layout.index));
    expect(wordsIn(tester), contains('4918'));
    tab.text = tab.text!.replaceFirst('{total}', '{daily}');
    tab.version++;
    await tab.show_(tester);
    expect(wordsIn(tester), allOf(isNot(contains('4918')), contains('daily is a table')));
    hold.dispose();
  });

  testWidgets('a story that wants to harm shows only its letters', (tester) async {
    const hostile = '<img src="x" onerror="alert(1)">';
    final hold = tester.ensureSemantics(), tab = Tab('# $hostile\n\n![$hostile](https://example.org/a.png) ![](../daily.sql) {no_step} [\u202Eevil](https://example.org)\n\n\$\$\\nonsense x\$\$\n\nHere \$\\frac{a\$ too.');
    await tab.show_(tester);
    expect(shown(tester), startsWith('$hostile\n'));
    final words = wordsIn(tester);
    for (final has in ['$hostile is not shown, because it is not in stories/pictures. Paste it here instead.', 'A picture is not shown', r'It cannot be drawn: \nonsense is not known.', r'\frac{a It cannot be drawn: something is missing at its end']) {
      expect(words, contains(has));
    }
    // What turns letters around shows as a dot.
    expect(shown(tester), contains('•evil'));
    expect(tab.core.sent, isEmpty);
    await see(tester, 'story-hostile');
    hold.dispose();
  });

  testWidgets('an equation at the very end keeps its place below its text', (tester) async {
    final hold = tester.ensureSemantics(), tab = Tab('One.\n\n\$\$a\$\$');
    await tab.show_(tester);
    await tester.tap(find.byType(Equation));
    await settle(tester);
    expect(shown(tester), 'One.\n\n\$\$a\$\$[]');
    // Behind it is no place in the text.
    await key(tester, LogicalKeyboardKey.end, isCtrl: true);
    await key(tester, LogicalKeyboardKey.arrowRight);
    expect(textOf(tester).selection.extentOffset, 11);
    await write(tester, '!');
    expect(textOf(tester).text, 'One.\n\n\$\$a\$\$!');
    await tester.pump(quiet);
    hold.dispose();
  });

  testWidgets('the right button brings its own menu', (tester) async {
    final hold = tester.ensureSemantics(), tab = Tab('One two.');
    await tab.show_(tester);
    await tester.tapAt(middleOf(tester, 'two'), buttons: kSecondaryButton, kind: PointerDeviceKind.mouse);
    await settle(tester);
    for (final words in ['Cut', 'Copy', 'Paste', 'Select all']) {
      expect(press(words), findsOneWidget);
    }
    await see(tester, 'story-menu');
    await tap(tester, press('Select all'));
    expect(textOf(tester).selection.textInside(tab.text!), 'One two.');
    hold.dispose();
  });
}

const cups = 'title = "Cups"\nacross = "date"\ndraw = [\n  { line = "cups", from = "daily", name = "Sold" },\n]\n';
final picture = base64Decode('iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==');

Finder dots(String card) => find.bySemanticsLabel('More about $card');

/// Where these letters of the file are in the window.
Offset middleOf(WidgetTester tester, String words) {
  final from = textOf(tester).text.indexOf(words), box = field(tester).getBoxesForSelection(TextSelection(baseOffset: from, extentOffset: from + words.length)).first;
  return field(tester).localToGlobal(box.toRect().center);
}

Future<void> at(WidgetTester tester, String words) async {
  await focus(tester);
  textOf(tester).selection = TextSelection.collapsed(offset: textOf(tester).text.indexOf(words) + 1);
  await settle(tester);
}

Future<void> focus(WidgetTester tester) async {
  await tester.showKeyboard(find.byType(EditableText));
  await settle(tester);
}

/// Letter by letter at the cursor, as the keyboard of the system does it.
Future<void> write(WidgetTester tester, String words) async {
  for (final letter in words.split('')) {
    final now = textOf(tester).value, from = now.selection.start;
    tester.testTextInput.updateEditingValue(TextEditingValue(text: now.text.replaceRange(from, now.selection.end, letter), selection: TextSelection.collapsed(offset: from + 1)));
    await tester.pump();
  }
  await settle(tester);
}

Future<void> key(WidgetTester tester, LogicalKeyboardKey which, {bool isCtrl = false, bool isShift = false}) async {
  if (isCtrl) await tester.sendKeyDownEvent(LogicalKeyboardKey.controlLeft);
  if (isShift) await tester.sendKeyDownEvent(LogicalKeyboardKey.shiftLeft);
  await tester.sendKeyEvent(which);
  if (isShift) await tester.sendKeyUpEvent(LogicalKeyboardKey.shiftLeft);
  if (isCtrl) await tester.sendKeyUpEvent(LogicalKeyboardKey.controlLeft);
  await settle(tester);
}
