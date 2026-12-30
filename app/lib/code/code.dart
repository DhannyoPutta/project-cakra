// The code of a step, to read and to change. It is saved a moment after the last key.

import 'dart:async';

import 'package:flutter/widgets.dart';

import '../core/here.dart';
import '../editor/editor.dart';
import '../look/theme.dart';
import '../look/wear.dart';
import '../parts/scrolled.dart';
import '../state.dart' show sentence;
import 'edits.dart';
import 'standing.dart';

/// It takes all the room there is, and scrolls itself.
class Code extends StatelessWidget {
  const Code({super.key, required this.step, required this.edits, required this.version});
  final String step;
  final Edits edits;

  /// Another one as soon as the file can be.
  final String version;

  @override
  Widget build(BuildContext context) {
    final edit = edits.of(step), isThen = Here.of(context).past != null;
    return Load<CodeRead>(
      key: ValueKey(step), what: 'code $step $version',
      load: (server, signal) async {
        final take = isThen ? null : edit.reading(), code = CodeRead(await server.read(step, 'code', signal: signal));
        take?.call(code);
        return code;
      },
      builder: (context, value, problem) => ListenableBuilder(listenable: edit, builder: (context, _) {
        // What was typed stays also when the file cannot be read any more.
        final isKnown = edit.last != null && problem == null && (value == null || value.version != null), isHere = !isThen && (edit.isUnsaved || isKnown);
        final code = isHere ? edit.last : value;
        if (code == null) return problem == null ? const SizedBox.shrink() : Scrolled.one(isText: true, about: 'Code of $step', Note(sentence(problem)));
        final (:is_, :theirs, :why) = edit.standing;
        final look = Look.of(context), file = code.file ?? step, isChanged = isHere && is_ == 'changed' && theirs != null;
        final head = [
          if (code.run case final run?) Printed(run),
          if (code.file != null && !isChanged) Text(file, style: look.words(size: Fonts.small, line: Fonts.lineSmall, isCode: true, colour: look.colours.soft)),
        ];
        if (!isHere) {
          return Scrolled(isText: true, about: 'Code of $step', slivers: [
            for (final one in head) SliverPadding(padding: const EdgeInsets.only(bottom: Gaps.s), sliver: SliverToBoxAdapter(child: one)),
            if (code.why case final why?) SliverToBoxAdapter(child: Note(sentence(why))),
            if (code.text case final text?) PrintedLong(text),
          ]);
        }
        const around = EdgeInsets.symmetric(horizontal: Gaps.l);
        return Padding(padding: const EdgeInsets.only(top: Gaps.m), child: Column(crossAxisAlignment: CrossAxisAlignment.stretch, spacing: Gaps.s, children: [
          for (final one in head) Padding(padding: around, child: one),
          if (why?.isNotEmpty ?? false) Padding(padding: around, child: NotSaved(edit.standing)),
          if (isChanged) Expanded(child: SingleChildScrollView(padding: around, child: WhichVersion(
            edit: edit, file: file, theirs: theirs.text, show: (_, text, marked) => _Version(key: ValueKey(text), file: file, text: text, marked: marked),
          )))
          else ...[
            if (edit.kept != null) Padding(padding: around, child: KeptWords(edit)),
            Expanded(child: _Write(key: ValueKey((edit, file)), edit: edit, file: file)),
          ],
        ]));
      }),
    );
  }
}

class _Write extends StatefulWidget {
  const _Write({super.key, required this.edit, required this.file});
  final Edit edit;
  final String file;

  @override
  State<_Write> createState() => _WriteState();
}

class _WriteState extends State<_Write> {
  Edit get _edit => widget.edit;

  /// It stays with the step, for the cursor and Ctrl-Z.
  late final CodeLineEditingController _code = switch (_edit.memory) {
    final CodeLineEditingController known when known.file == widget.file => known,
    _ => CodeLineEditingController.fromText(_edit.text, file: widget.file),
  };

  @override
  void initState() {
    super.initState();
    _edit
      ..memory = _code
      ..addListener(_meet);
    _meet();
  }

  /// Nothing happens if this is what was typed.
  void _meet() => _code.meet(_edit.text);

  void _save() => unawaited(_edit.flush());

  @override
  void dispose() {
    _edit.removeListener(_meet);
    // Whoever hears of it can be built again only when this is over.
    scheduleMicrotask(_save);
    super.dispose();
  }

  @override
  Widget build(BuildContext context) => CodeEditor(controller: _code, onChanged: _edit.type, onSave: _save);
}

/// Only to look at, with the lines marked that the other one does not have.
class _Version extends StatefulWidget {
  const _Version({super.key, required this.file, required this.text, required this.marked});
  final String file, text;
  final Set<int> marked;

  @override
  State<_Version> createState() => _VersionState();
}

class _VersionState extends State<_Version> {
  late final _code = CodeLineEditingController.fromText(widget.text, file: widget.file);

  @override
  void dispose() {
    _code.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) => CodeEditor(controller: _code, isReadOnly: true, wraps: true, isAsTall: true, marked: widget.marked, label: widget.file);
}
