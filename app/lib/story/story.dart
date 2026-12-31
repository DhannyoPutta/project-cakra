// The story of a step, for whoever wants to explain it. One writes it as in any other editor
// and sees at once what it looks like. Values and charts in it show the newest results, and
// nothing ever runs because of it.

import 'dart:async';
import 'dart:convert';
import 'dart:typed_data';

import 'package:flutter/widgets.dart' hide Column;
import 'package:flutter/widgets.dart' as widgets show Column;

import '../code/edits.dart';
import '../code/standing.dart';
import '../core/door.dart';
import '../core/here.dart';
import '../core/server.dart';
import '../look/theme.dart';
import '../look/wear.dart';
import '../named.dart';
import '../parts/scrolled.dart';
import '../state.dart' hide Standing;
import '../system/system.dart';
import '../views/card_form.dart';
import '../views/card_parts.dart';
import '../views/views.dart' hide Column;
import 'editor.dart';
import 'insets.dart';
import 'read.dart' as pieces show read;
import 'read.dart' show CardInset, Inset;
import 'tools.dart';
import 'write.dart' as write;

const _hint = 'What does this step do, and why? Write it here.';

/// It takes all the room there is, and scrolls itself.
class Story extends StatelessWidget {
  const Story({super.key, required this.step, required this.state, required this.edits, required this.version, required this.parts});
  final String step;
  final Project state;
  final Edits edits;

  /// Another one as soon as the file is.
  final String version;
  final CardParts parts;

  @override
  Widget build(BuildContext context) {
    final edit = edits.of(step);
    return Load<CodeRead>(
      key: ValueKey(step), what: 'story $step $version',
      load: (server, signal) async {
        final take = edit.reading(), story = CodeRead(await server.read(step, 'story', signal: signal));
        take(story);
        return story;
      },
      builder: (context, value, problem) => ListenableBuilder(listenable: edit, builder: (context, _) {
        // What was typed stays also when the file cannot be read any more.
        final isHere = edit.isUnsaved || (value != null && edit.last != null), standing = edit.standing, theirs = standing.theirs;
        if (!isHere) return problem == null ? const SizedBox.shrink() : Scrolled.one(isText: true, Note(sentence(problem)));
        const around = EdgeInsets.symmetric(horizontal: Gaps.l);
        final isChanged = standing.is_ == 'changed' && theirs != null, hasTrouble = standing.why?.isNotEmpty ?? false;
        return Padding(padding: const EdgeInsets.only(top: Gaps.m), child: widgets.Column(crossAxisAlignment: CrossAxisAlignment.stretch, spacing: Gaps.s, children: [
          if (hasTrouble) Padding(padding: around, child: NotSaved(standing)),
          if (isChanged) Expanded(child: SingleChildScrollView(padding: around, child: WhichVersion(edit: edit, file: edit.last?.file ?? step, theirs: theirs.text)))
          else ...[
            if (edit.kept != null) Padding(padding: around, child: KeptWords(edit)),
            Expanded(child: StoryWriting(key: ObjectKey(edit), step: step, state: state, edit: edit, parts: parts)),
          ],
        ]));
      }),
    );
  }
}

/// The story as it was in an earlier run. It needs a key for each run and step.
class ToldStory extends StatelessWidget {
  const ToldStory({super.key, required this.step, required this.state, required this.parts});
  final String step;
  final Project state;
  final CardParts parts;

  @override
  Widget build(BuildContext context) => Load<CodeRead>(
    what: 'story', load: (server, signal) async => CodeRead(await server.read(step, 'story', signal: signal)),
    builder: (context, value, problem) {
      if (problem != null) return Scrolled.one(isText: true, Note(sentence(problem)));
      if (value == null) return const SizedBox.shrink();
      final text = value.text ?? '';
      if (text.isEmpty) return Scrolled.one(isText: true, const Note('This step had no story in this run.'));
      return Padding(padding: const EdgeInsets.only(top: Gaps.m), child: _Drawn(step: step, state: state, parts: parts, text: text));
    },
  );
}

/// How long nobody has to write before a card is read.
const _quiet = Duration(milliseconds: 300);

/// The text with all that stands in it.
class _Drawn extends StatefulWidget {
  const _Drawn({required this.step, required this.state, required this.parts, required this.text, this.editor, this.writing, this.acts, this.memory, this.isHeld = false});
  final String step;
  final Project state;
  final CardParts parts;
  final String text;
  final GlobalKey<StoryEditorState>? editor;
  final Writing? writing;
  final CardActs? acts;
  final StoryMemory? memory;
  final bool isHeld;

  @override
  State<_Drawn> createState() => _DrawnState();
}

class _DrawnState extends State<_Drawn> {
  late final _editor = widget.editor ?? GlobalKey<StoryEditorState>();

  /// One for each inset, which so keeps what it knows when the cursor comes to it.
  final _keys = <String, GlobalKey>{};
  Map<String, Shown> _cards = const {};
  List<String> _texts = const [];
  Signal _signal = Signal();
  Timer? _wait;
  String? _asked;

  /// Why a link did not open.
  String? _trouble;

  String get _names => [for (final step in widget.state.steps ?? const <Step>[]) step.name].join(' ');

  @override
  void didUpdateWidget(_Drawn old) {
    super.didUpdateWidget(old);
    if (old.text != widget.text) _trouble = null;
    _readCards();
  }

  @override
  void dispose() {
    _signal.abort();
    _wait?.cancel();
    super.dispose();
  }

  void _onInsets(Map<String, Inset> insets) {
    _texts = [for (final inset in insets.values) if (inset is CardInset) inset.text];
    _readCards();
  }

  void _readCards() {
    final texts = _texts;
    // A step that gives something else can make a card right or wrong.
    final what = jsonEncode([texts, [for (final step in widget.state.steps ?? const <Step>[]) [step.name, for (final result in step.results) [result.name, result.type]]]]);
    if (what == _asked) return;
    final isFirst = _asked == null;
    _asked = what;
    _signal.abort();
    final signal = _signal = Signal();
    _wait?.cancel();
    if (texts.isNotEmpty) isFirst ? _read(texts, signal) : _wait = Timer(_quiet, () => _read(texts, signal));
  }

  Future<void> _read(List<String> texts, Signal signal) async {
    try {
      final cards = await Here.of(context).readCards(texts, signal: signal);
      if (signal.isOver || !mounted) return;
      setState(() => _cards = {for (final (i, card) in cards.indexed) texts[i]: Shown(card)});
    } on Object {
      // The app says by itself that the core does not answer. Then the next change asks again.
      if (!signal.isOver) _asked = '';
    }
  }

  Widget _stand(BuildContext context, String key, Inset inset, {required bool isBlock}) {
    final acts = widget.acts;
    T now<T extends Inset>(T old) => switch (_editor.currentState?.insetOf(key)) { final T now => now, _ => old };
    return KeyedSubtree(
      key: _keys[key] ??= GlobalKey(),
      child: InsetView(
        inset: inset, isBlock: isBlock, card: inset is CardInset ? _cards[inset.text] : null, state: widget.state, parts: widget.parts,
        acts: acts == null ? null : (onChange: (inset, card) => widget.acts?.onChange(now(inset), card), onDelete: (inset) => widget.acts?.onDelete(now(inset))),
        onText: () => _editor.currentState?.goTo(now(inset).from),
      ),
    );
  }

  Future<void> _open(String address) async {
    String? trouble;
    try {
      await system.openAddress(address);
    } on Object catch (error) {
      trouble = sentence(wordsOf(error));
    }
    if (mounted) setState(() => _trouble = trouble);
  }

  @override
  Widget build(BuildContext context) => widgets.Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
    if (_trouble case final trouble?) _Said(trouble, isWrong: true),
    Expanded(child: StoryEditor(
      key: _editor, label: 'Story of ${widget.step}', text: widget.text, names: _names, isValue: (name) => (widget.state.steps ?? const <Step>[]).any((step) => step.name == name),
      stand: _stand, standsFor: (widget.state, _cards, widget.parts), spansOf: spansOfEquation, onInsets: _onInsets, onOpen: (address) => unawaited(_open(address)), writing: widget.writing, memory: widget.memory, isHeld: widget.isHeld,
    )),
  ]);
}

/// A line above the text.
class _Said extends StatelessWidget {
  const _Said(this.words, {required this.isWrong});
  final String words;
  final bool isWrong;

  @override
  Widget build(BuildContext context) {
    final look = Look.of(context);
    return Padding(
      padding: const EdgeInsets.fromLTRB(Gaps.l, Gaps.s, Gaps.l, 0),
      child: Semantics(liveRegion: true, child: Named(words, style: look.words(size: Fonts.small, line: Fonts.line, colour: isWrong ? look.colours.note : look.colours.soft))),
    );
  }
}

/// A card that somebody works on. `inset` is the one that it is instead of.
typedef _Draft = ({Shows shows, CardInset? inset});

/// What a picture begins with: PNG, JPEG, GIF and WebP.
bool isPicture(Uint8List bytes) {
  bool has(List<int> own, [int from = 0]) => bytes.length >= from + own.length && Iterable<int>.generate(own.length).every((i) => bytes[from + i] == own[i]);
  return has([0x89, 0x50, 0x4e, 0x47]) || has([0xff, 0xd8, 0xff]) || has([0x47, 0x49, 0x46, 0x38]) || (has([0x52, 0x49, 0x46, 0x46]) && has([0x57, 0x45, 0x42, 0x50], 8));
}

class StoryWriting extends StatefulWidget {
  const StoryWriting({super.key, required this.step, required this.state, required this.edit, required this.parts});
  final String step;
  final Project state;
  final Edit edit;
  final CardParts parts;

  @override
  State<StoryWriting> createState() => StoryWritingState();
}

class StoryWritingState extends State<StoryWriting> {
  final _editor = GlobalKey<StoryEditorState>();
  late final _memory = widget.edit.memory as StoryMemory?;
  // It is still there after a look at another tab.
  late _Draft? _draft = widget.edit.draft as _Draft?;
  late Server _server;
  late final StreamSubscription<Drop> _drops;
  bool _isSending = false, _isHeld = false;
  ({String words, bool isWrong})? _said;

  Edit get _edit => widget.edit;

  @override
  void initState() {
    super.initState();
    _drops = system.dropped.listen((drop) {
      if (_draft == null && (_editor.currentState?.goUnder(drop.at) ?? false)) unawaited(_takeFrom(drop.pictures));
    });
  }

  @override
  void didChangeDependencies() {
    super.didChangeDependencies();
    _server = Here.of(context);
  }

  @override
  void deactivate() {
    if (_editor.currentState case final editor?) _edit.memory = editor.memory;
    super.deactivate();
  }

  @override
  void dispose() {
    unawaited(_drops.cancel());
    // Whoever hears of it is not built now.
    scheduleMicrotask(_edit.flush);
    super.dispose();
  }

  void _say(String? words, {bool isWrong = false}) {
    if (mounted) setState(() => _said = words == null ? null : (words: words, isWrong: isWrong));
  }

  void _setDraft(_Draft? draft) {
    _edit.draft = draft;
    if (!mounted) return;
    final wasThere = _draft != null;
    setState(() => _draft = draft);
    // Only then the text shows again, and can have the cursor.
    if (wasThere && draft == null) WidgetsBinding.instance.addPostFrameCallback((_) => _editor.currentState?.comeBack());
  }

  void _change(write.Way how) {
    _say(null);
    _editor.currentState
      ?..change(how)
      ..focus();
  }

  /// Also if another tab shows by now. Then it goes to the end.
  void _put(write.Way how) {
    if (_editor.currentState case final editor?) {
      editor.change(how);
      return;
    }
    final text = _edit.text;
    _edit.type(write.withEdit(text, how(text, (from: text.length, to: text.length))));
  }

  Future<void> takePictures(List<Uint8List> files) async {
    final pictures = files.where(isPicture).toList();
    if (pictures.isEmpty) return _say('Only pictures can go into a story.', isWrong: true);
    _say(pictures.length == 1 ? 'Saving the picture…' : 'Saving the pictures…');
    try {
      for (final picture in pictures) {
        _put(write.picture(await _server.savePicture(widget.step, picture)));
      }
      _say(null);
    } on Object catch (error) {
      _say(sentence(wordsOf(error)), isWrong: true);
    }
  }

  Future<void> _takeFrom(FutureOr<List<Uint8List>?> Function() files) async {
    try {
      if (await files() case final files? when files.isNotEmpty) await takePictures(files);
    } on Object catch (error) {
      _say(sentence(wordsOf(error)), isWrong: true);
    }
  }

  Future<bool> _paste() async {
    final picture = await system.copiedPicture();
    if (picture == null) return false;
    unawaited(takePictures([picture]));
    return true;
  }

  /// Where a card is now. Somebody can have changed the text since then.
  CardInset? _placeOf(CardInset card) {
    final same = [for (final piece in pieces.read(_edit.text)) if (piece is CardInset && piece.text == card.text) piece];
    same.sort((one, other) => (one.from - card.from).abs().compareTo((other.from - card.from).abs()));
    return same.firstOrNull;
  }

  Future<String?> _save() async {
    final draft = _draft;
    if (draft == null) return null;
    setState(() => _isSending = true);
    try {
      final text = await _server.writeCard(draft.inset?.text ?? '', finished(draft.shows).json), old = draft.inset == null ? null : _placeOf(draft.inset!);
      if (draft.inset != null && old == null) return 'This chart changed in the meantime. Press Cancel to see what it is now.';
      _put(old == null ? write.card(text) : (_, _) => write.changeCard(old.range, text));
      _setDraft(null);
      return null;
    } on Object catch (error) {
      return wordsOf(error);
    } finally {
      if (mounted) setState(() => _isSending = false);
    }
  }

  @override
  Widget build(BuildContext context) {
    final StoryWriting(:step, :state, :edit, :parts) = widget;
    final draft = _draft;
    return Stack(children: [
      // It keeps its place and its cursor while the form stands in front of it.
      Positioned.fill(child: Offstage(offstage: draft != null, child: ExcludeFocus(excluding: draft != null, child: widgets.Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
        TextFieldTapRegion(child: Focus(
          canRequestFocus: false, skipTraversal: true, onFocusChange: (isHeld) => setState(() => _isHeld = isHeld),
          child: Tools(
            state: state, onChange: _change, onChart: () => _setDraft((shows: nothingShown, inset: null)), onPicture: () => _takeFrom(() => system.choosePictures('Pictures for the story')),
          ),
        )),
        if (_said case (:final words, :final isWrong)) _Said(words, isWrong: isWrong),
        Expanded(child: _Drawn(
          step: step, state: state, parts: parts, text: edit.text, editor: _editor, memory: _memory, isHeld: _isHeld,
          writing: (onType: edit.type, onSave: edit.flush, hint: _hint, onPaste: _paste),
          acts: (
            onChange: (inset, card) => _setDraft((shows: showsOf(card), inset: inset)),
            onDelete: (inset) {
              final old = _placeOf(inset);
              if (old != null) _change((text, _) => write.without(text, old.range));
            },
          ),
        )),
      ])))),
      if (draft != null) Positioned.fill(child: SingleChildScrollView(
        padding: const EdgeInsets.fromLTRB(Gaps.l, 0, Gaps.l, Gaps.l),
        child: CardForm(state: state, chosen: step, parts: parts, form: (
          shows: draft.shows, isNew: draft.inset == null, isSending: _isSending, save: _save, drop: () => _setDraft(null),
          write: (how) {
            if (_draft case final now?) _setDraft((shows: how(now.shows), inset: now.inset));
          },
        )),
      )),
    ]);
  }
}
