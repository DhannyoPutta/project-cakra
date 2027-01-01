// The small window "New project": what it is called, where it goes, and data to begin with.

import 'dart:async';

import 'package:flutter/widgets.dart';

import '../core/door.dart' show wordsOf;
import '../look/theme.dart';
import '../look/wear.dart';
import '../parts/button.dart';
import '../parts/field.dart';
import '../parts/message.dart';
import '../parts/window.dart';
import '../system/system.dart';
import 'making.dart';

class NewProject extends StatefulWidget {
  const NewProject({super.key, required this.making, required this.onClose});
  final Making making;
  final VoidCallback onClose;

  @override
  State<NewProject> createState() => _NewProjectState();
}

class _NewProjectState extends State<NewProject> {
  /// Null until somebody types one. Until then it is called as its data.
  String? _typed;
  String _name = '';

  /// What somebody chose: a folder that the project goes into, and a file or a folder with data.
  String? _around, _data;

  /// Where it would be. The core says it.
  String? _folder;
  String? _problem;

  /// Only the last question counts, and `_create` waits for its answer.
  int _asked = 0;
  Future<void>? _answer;

  @override
  void initState() {
    super.initState();
    _answer = _place();
  }

  Future<void> _place() async {
    final asked = ++_asked;
    try {
      final (:name, :folder) = await widget.making.place(name: _typed, data: _typed == null ? _data : null, around: _around);
      if (!mounted || asked != _asked) return;
      setState(() {
        _folder = folder;
        if (_typed == null) _name = name;
      });
    } on Object catch (error) {
      if (mounted && asked == _asked) setState(() {
        _folder = null;
        _problem = wordsOf(error);
      });
    }
  }

  void _change(VoidCallback how) {
    setState(() {
      how();
      _problem = null;
    });
    widget.making.forget();
    _answer = _place();
  }

  Future<void> _choose(Future<String?> Function() ask, void Function(String path) use) async {
    try {
      final path = await ask();
      if (path != null && mounted) _change(() => use(path));
    } on Object catch (error) {
      if (mounted) setState(() => _problem = wordsOf(error));
    }
  }

  Future<void> _create() async {
    if (_name.trim().isEmpty) return setState(() => _problem = 'The project needs a name');
    await _answer;
    if (_folder case final folder? when mounted && !widget.making.isSending) {
      final isThere = await widget.making.make(name: _name, folder: folder, data: _data);
      if (isThere && mounted) widget.onClose();
    }
  }

  static String _last(String path) => path.split(RegExp(r'[/\\]')).lastWhere((part) => part.isNotEmpty, orElse: () => path);

  @override
  Widget build(BuildContext context) => WindowAbove(
    title: 'New project', closeWords: 'Close', onClose: widget.onClose, width: 540, height: 560,
    child: ListenableBuilder(listenable: widget.making, builder: (context, _) => _inside(Look.of(context))),
  );

  Widget _inside(Look look) {
    final making = widget.making, isBusy = making.isSending, problem = _problem ?? (making.problem?.what == ofWindow ? making.problem!.why : null), data = _data;
    final soft = look.words(size: Fonts.calm, line: Fonts.line, colour: look.colours.soft);
    // As high as what is in it.
    return SingleChildScrollView(primary: false, padding: const EdgeInsets.all(Gaps.xl), child: Column(crossAxisAlignment: CrossAxisAlignment.stretch, mainAxisSize: MainAxisSize.min, spacing: Gaps.l, children: [
      _Line('Name', child: TextField(
        words: 'Name', value: _name, isFirst: true, isPicked: true, width: double.infinity, isOff: isBusy, hint: 'Such as Sales 2027', onEnter: () => unawaited(_create()),
        onType: (name) => _change(() => _typed = _name = name),
      )),
      _Line('Where', acts: [
        Button('Change', about: 'Change where it goes', isOff: isBusy, onPress: () => unawaited(_choose(
          () => system.chooseFolder('The folder that it goes into', start: _around), (path) => _around = path,
        ))),
      ], child: _Shown(_folder ?? '', isCode: true)),
      _Line('Data to begin with, if you have some', acts: [
        if (data != null) SignButton(words: 'Without data', sign: Signs.close, isOff: isBusy, onPress: () => _change(() => _data = null)),
        Button('File…', about: 'Choose a file with data', isOff: isBusy, onPress: () => unawaited(_choose(() => system.chooseData('Data to begin with'), (path) => _data = path))),
        Button('Folder…', about: 'Choose a folder with data', isOff: isBusy, onPress: () => unawaited(_choose(() => system.chooseFolder('Data to begin with'), (path) => _data = path))),
      ], child: _Shown(data == null ? 'None' : _last(data), isSoft: data == null)),
      Text([
        if (data != null) 'The data is copied into the project. The original stays as it is.',
        'This makes a folder with one small text file, cakrawala.toml.',
      ].join('\n'), style: soft),
      if (problem != null) Message(kind: 'wrong', isSaid: true, child: Text(problem)),
      Row(mainAxisAlignment: MainAxisAlignment.end, spacing: Gaps.s, children: [
        Button('Cancel', about: isBusy ? 'Cancel, and make no project' : null, onPress: widget.onClose),
        Button('Create', kind: 'main', isOff: _folder == null, isWorking: isBusy, onPress: () => unawaited(_create())),
      ]),
    ]));
  }
}

/// A value with its name above it, and at the right what changes it.
class _Line extends StatelessWidget {
  const _Line(this.words, {required this.child, this.acts = const []});
  final String words;
  final Widget child;
  final List<Widget> acts;

  @override
  Widget build(BuildContext context) {
    final look = Look.of(context);
    return Column(crossAxisAlignment: CrossAxisAlignment.stretch, spacing: Gaps.xs, children: [
      Text(words, style: look.words(size: Fonts.calm, line: Fonts.line, colour: look.colours.soft)),
      Row(spacing: Gaps.s, children: [Expanded(child: child), ...acts]),
    ]);
  }
}

/// Looks like a field, but is chosen and not typed.
class _Shown extends StatelessWidget {
  const _Shown(this.words, {this.isCode = false, this.isSoft = false});
  final String words;
  final bool isCode, isSoft;

  @override
  Widget build(BuildContext context) {
    final look = Look.of(context), colours = look.colours;
    return Container(
      height: Heights.row, alignment: Alignment.centerLeft, padding: const EdgeInsets.symmetric(horizontal: Gaps.s),
      decoration: BoxDecoration(
        border: Border.all(color: colours.edge, width: Shapes.line), borderRadius: BorderRadius.circular(Shapes.roundButton),
      ),
      child: Text(words, maxLines: 1, overflow: TextOverflow.ellipsis, style: look.words(
        size: isCode ? Fonts.small : Fonts.calm, line: Fonts.line, isCode: isCode, colour: isSoft ? colours.soft : null,
      )),
    );
  }
}
