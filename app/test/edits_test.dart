import 'dart:async';
import 'dart:io';

import 'package:cakrawala_app/code/edits.dart';
import 'package:cakrawala_app/core/door.dart';
import 'package:flutter_test/flutter_test.dart';

import 'core_with_answers.dart';

CodeRead read(String text) => CodeRead({'run': null, 'file': 'a.sql', 'text': text, 'version': 'v $text', 'why': null});
const full = Refusal('trouble', 'The disk is full'), gone = SocketException('gone');
Standing changed(String theirs, [String? why]) => (is_: 'changed', theirs: (text: theirs, version: 'v $theirs'), why: why);

/// A file that other programs change too.
class Disk {
  Disk(this.text) {
    edit.reading()(read(text));
  }
  String text;
  final sent = <({String text, String before, String? other})>[];

  /// Holds back the answer, if it is there.
  Completer<void>? gate;
  Object? error;
  late final edit = Edit(({required text, required before, other}) async {
    sent.add((text: text, before: before, other: other));
    await gate?.future;
    if (error != null) throw error!;
    if (before != 'v ${this.text}' && text != this.text) return {'version': null, 'now': {'text': this.text, 'version': 'v ${this.text}'}};
    this.text = text;
    return {'version': 'v $text', 'now': null};
  });
}

void main() {
  testWidgets('it is saved once, a moment after the last key', (tester) async {
    final disk = Disk('a'), edit = disk.edit, almost = quiet - const Duration(milliseconds: 1);
    edit.type('ab');
    await tester.pump(almost);
    edit.type('abc');
    await tester.pump(almost);
    expect(disk.sent, isEmpty);
    expect(edit.standing.is_, 'saving');
    await tester.pump(const Duration(milliseconds: 1));
    expect(await edit.flush(), isTrue);
    expect(disk.sent, [(text: 'abc', before: 'v a', other: null)]);
    expect(edit.standing.is_, 'saved');
    // Taken back before it was saved, so there is nothing to save.
    edit.type('abcd');
    edit.type('abc');
    expect(edit.standing.is_, 'saved');
    await tester.pump(quiet);
    expect(disk.sent.length, 1);
  });

  testWidgets('it tries again by itself if the core did not answer', (tester) async {
    final disk = Disk('a')..error = gone;
    disk.edit.type('ab');
    await tester.pump(quiet);
    expect(disk.edit.standing.is_, 'trouble');
    disk.error = null;
    await tester.pump(const Duration(seconds: 3));
    expect(disk.text, 'ab');
    expect(disk.edit.standing.is_, 'saved');
    // Nothing goes on once it is gone.
    disk.edit.type('abc');
    disk.edit.dispose();
  });

  test('what is typed while it saves is saved after that', () async {
    final disk = Disk('a'), edit = disk.edit, gate = disk.gate = Completer();
    edit.type('ab');
    final flushed = edit.flush();
    edit.type('abc');
    gate.complete();
    expect(await flushed, isTrue);
    expect([for (final one in disk.sent) (one.text, one.before)], [('ab', 'v a'), ('abc', 'v ab')]);
    expect(disk.text, 'abc');
  });

  test('an old answer does not take back what was typed', () async {
    final disk = Disk('a'), edit = disk.edit, early = edit.reading();
    edit.type('ab');
    await edit.flush();
    early(read('a'));
    expect(edit.text, 'ab');
    // One that began while it was saving is no better.
    final gate = disk.gate = Completer();
    edit.type('abc');
    final flushed = edit.flush(), during = edit.reading();
    gate.complete();
    await flushed;
    during(read('ab'));
    expect(edit.text, 'abc');
    expect(edit.standing.is_, 'saved');
  });

  test('a change from outside shows if nothing was typed', () {
    final edit = Disk('a').edit;
    var news = 0;
    edit.addListener(() => news++);
    edit.reading()(read('theirs'));
    expect((edit.text, news), ('theirs', 1));
    edit.reading()(read('theirs'));
    expect(news, 1);
  });

  for (final which in ['mine', 'theirs']) {
    test('of two changes, $which stays and the other one is sent along', () async {
      final disk = Disk('a'), edit = disk.edit;
      edit.type('mine');
      disk.text = 'theirs';
      expect(await edit.flush(), isFalse);
      expect(edit.standing, changed('theirs'));
      expect(disk.text, 'theirs');
      // Whatever happens until then, nothing is sent.
      edit.type('mine');
      expect(await edit.flush(), isFalse);
      expect(disk.sent.length, 1);

      // It changes once more, so the user is asked about that.
      disk.text = 'newer';
      if (which == 'mine') {
        await edit.keep(which);
        expect(edit.standing, changed('newer'));
        expect(edit.text, 'mine');
      } else {
        edit.reading()(read('newer'));
      }

      await edit.keep(which);
      final (kept, other) = which == 'mine' ? ('mine', 'newer') : ('newer', 'mine');
      expect(disk.sent.last, (text: kept, before: 'v newer', other: other));
      expect((disk.text, edit.text, edit.standing.is_), (kept, kept, 'saved'));

      // The user can still decide otherwise, and back, until somebody types.
      for (final (now, before) in [(other, kept), (kept, other)]) {
        expect(edit.kept?.other, now);
        await edit.takeOther();
        expect((disk.text, edit.text, disk.sent.last.other), (now, now, before));
      }
      expect(edit.kept?.which, which);
      edit.type('more');
      expect(edit.kept, null);
      edit.dispose();
    });
  }

  test('the same change in two places is none', () async {
    final disk = Disk('a'), edit = disk.edit;
    edit.type('both');
    disk.text = 'both';
    edit.reading()(read('both'));
    expect(edit.standing.is_, 'saved');
    expect(await edit.flush(), isTrue);
    expect(disk.sent, isEmpty);
  });

  test('what could not be saved stays, and is tried again', () async {
    final disk = Disk('a')..error = full, edit = disk.edit;
    edit.type('ab');
    expect(await edit.flush(), isFalse);
    expect(edit.standing, (is_: 'trouble', theirs: null, why: 'The disk is full'));
    expect(edit.isUnsaved, isTrue);
    disk.error = null;
    expect(await edit.flush(), isTrue);
    expect(disk.text, 'ab');

    // The decision too.
    edit.type('mine');
    disk.text = 'theirs';
    await edit.flush();
    disk.error = full;
    for (final which in ['mine', 'theirs']) {
      await edit.keep(which);
      expect(edit.standing, changed('theirs', 'The disk is full'));
      expect(edit.text, 'mine');
    }
  });

  test('if the other version cannot be taken now, the one that is there is not lost', () async {
    final disk = Disk('a'), edit = disk.edit;
    edit.type('mine');
    disk.text = 'theirs';
    await edit.flush();
    await edit.keep('mine');
    disk.error = gone;
    await edit.takeOther();
    expect(edit.text, 'mine');
    expect(edit.standing, (is_: 'trouble', theirs: null, why: wordsOf(gone)));
    expect(edit.kept, (which: 'mine', other: 'theirs'));
    disk.error = null;
    await edit.takeOther();
    expect((disk.text, disk.sent.last.other, edit.standing.is_), ('theirs', 'mine', 'saved'));

    // Somebody typed in the meantime. The next save has the version that goes with it.
    await edit.takeOther();
    final gate = disk.gate = Completer();
    disk.error = gone;
    final taking = edit.takeOther();
    edit.type('theirs and more');
    gate.complete();
    await taking;
    disk.error = disk.gate = null;
    expect(await edit.flush(), isTrue);
    expect((disk.text, disk.sent.last.other), ('theirs and more', 'mine'));
    edit.type('later');
    await edit.flush();
    expect(disk.sent.last.other, null);
    edit.dispose();
  });

  test('all edits of a project are saved together, each to its own file', () async {
    final core = MadeUp((path, body) => path.contains('bad') ? throw full : {'version': 'v2', 'now': null});
    for (final what in ['code', 'story']) {
      core.asked.clear();
      final edits = Edits(core.server, what);
      for (final step in ['good', 'bad', 'same']) {
        edits.of(step).reading()(read('a'));
      }
      edits.of('good').type('b');
      edits.of('bad').type('b');
      expect(edits.isUnsaved, isTrue);
      expect(await edits.flush(), ['bad']);
      expect([for (final (path, _) in core.asked) path], ['/api/at/4/steps/good/$what', '/api/at/4/steps/bad/$what']);
      expect(edits.undecided(), isEmpty);
      edits.forget('bad');
      expect(edits.isUnsaved, isFalse);
      edits.dispose();
    }
  });

  test('lines that only one of two texts has', () {
    (List<int>, List<int>) lines(String one, String two) => switch (differingLines(one, two)) { (:final one, :final two) => (one.toList(), two.toList()) };
    expect(lines('a\nb\nc', 'a\nb\nc').toString(), '([], [])');
    expect(lines('a\nb\nc', 'a\nx\nc').toString(), '([1], [1])');
    expect(lines('a\nb\nc\nd', 'x\na\nb\nd\ny').toString(), '([2], [0, 4])');
    expect(lines('', 'a').toString(), '([0], [0])');
    final long = [for (var i = 0; i < 3000; i++) 'one $i'].join('\n'), other = long.replaceAll('one', 'two');
    final (one, two) = lines('same\n$long', 'same\n$other');
    expect((one.length, two.length), (3000, 3000));
  });
}
