// The middle of the board while somebody looks closer: the pipe on top, and the data below it. And
// what the three tabs around it show.

import 'dart:async';

import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';

import '../look/theme.dart';
import '../look/wear.dart';
import '../core/things.dart' show Named;
import '../parts/button.dart';
import '../parts/choice.dart' show OneOf;
import '../parts/hint.dart';
import '../parts/list.dart';
import '../parts/panel.dart';
import '../parts/scrolled.dart';
import '../parts/tabs.dart' show Bar;
import '../state.dart';
import 'closer.dart';

class Stage extends StatefulWidget {
  const Stage({super.key, required this.closer, required this.state, required this.onStep});
  final Closer closer;
  final Project state;

  /// Goes to another step, and stays here if that has something to look at.
  final ValueChanged<String> onStep;

  @override
  State<Stage> createState() => _StageState();
}

class _StageState extends State<Stage> {
  bool _isSeen = true;

  @override
  void initState() {
    super.initState();
    FocusManager.instance.addLateKeyEventHandler(_onKey);
  }

  @override
  void dispose() {
    FocusManager.instance.removeLateKeyEventHandler(_onKey);
    super.dispose();
  }

  KeyEventResult _onKey(KeyEvent event) {
    final keys = HardwareKeyboard.instance;
    if (event is KeyUpEvent || !_isSeen || isTyping() || keys.isControlPressed || keys.isMetaPressed || keys.isAltPressed) return KeyEventResult.ignored;
    if (event.logicalKey == LogicalKeyboardKey.escape) {
      widget.closer.back();
      return KeyEventResult.handled;
    }
    return widget.closer.lens?.onKey(event) ?? false ? KeyEventResult.handled : KeyEventResult.ignored;
  }

  /// The steps right before and after this one.
  ({List<String> before, List<String> after}) get _around {
    final step = widget.closer.step, steps = widget.state.steps ?? const <Step>[];
    final own = steps.where((one) => one.name == step).firstOrNull;
    return (
      before: {for (final input in own?.inputs ?? const <Input>[]) input.from}.toList(),
      after: [for (final one in steps) if (one.inputs.any((input) => input.from == step)) one.name],
    );
  }

  static const _most = 4;

  List<Widget> _pipe(BuildContext context) {
    final look = Look.of(context), closer = widget.closer, steps = {for (final one in widget.state.steps ?? const <Step>[]) one.name: one};
    final (:before, :after) = _around;
    final arrow = Text('→', style: look.words(size: Fonts.calm, colour: look.colours.soft));
    Widget chip(String name) {
      final step = steps[name], can = step != null && lookable(step) != null;
      return Button(name, isLow: true, kind: 'text', isOff: !can, hint: can ? 'Look at $name' : 'There is nothing to look at', onPress: () => widget.onStep(name));
    }

    Widget some(List<String> names) => Row(mainAxisSize: MainAxisSize.min, spacing: Gaps.s, children: [
      for (final name in names.take(_most)) chip(name), if (names.length > _most) Hint(words: names.skip(_most).join(', '), child: Text('+${names.length - _most}', style: look.words(size: Fonts.small, colour: look.colours.soft))),
    ]);
    final thing = closer.thing;
    return [
      Button('Cards', sign: Signs.back, isLow: true, hint: 'Back to the cards (Escape)', onPress: closer.close),
      Row(mainAxisSize: MainAxisSize.min, spacing: Gaps.xs, children: [
        if (before.isNotEmpty) ...[some(before), arrow],
        Button(closer.step!, isLow: true, isOn: true, onPress: closer.hasWall && thing != null ? closer.back : () {}),
        if (after.isNotEmpty) ...[arrow, some(after)],
      ]),
    ];
  }

  @override
  Widget build(BuildContext context) {
    _isSeen = Visibility.of(context);
    final closer = widget.closer, look = Look.of(context), lens = closer.lens, thing = closer.thing;
    final soft = look.words(size: Fonts.small, line: Fonts.lineSmall, colour: look.colours.soft);
    return Semantics(container: true, explicitChildNodes: true, label: 'Looking closer at ${closer.step}', child: Panel(padding: EdgeInsets.zero, child: ClipRRect(
      borderRadius: BorderRadius.circular(Shapes.roundPanel),
      child: Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
        Bar(isSignFirst: true, children: _pipe(context), end: [
          if (closer.named.isNotEmpty) Padding(padding: const EdgeInsets.only(right: Gaps.xs), child: OneOf<Named?>(
            words: 'How the table shows', isLow: true, value: closer.ofNamed, onPick: closer.showNamed,
            all: [(null, 'Rows'), for (final one in closer.named.take(2)) (one, closer.named.length == 1 ? 'Files' : 'Files in ${one.step}')],
          )),
        ]),
        if (closer.trouble case final trouble?) Padding(padding: const EdgeInsets.all(Gaps.l), child: Column(crossAxisAlignment: CrossAxisAlignment.start, mainAxisSize: MainAxisSize.min, spacing: Gaps.m, children: [
          Note(sentence(large(trouble))),
          if (closer.hasBytes) Button('Show its bytes', onPress: () => unawaited(closer.showBytes())),
        ]))
        else if (lens == null) const Padding(padding: EdgeInsets.all(Gaps.l), child: _Soon())
        else ...[
          // A table has a line of its own that says all of this.
          if (thing != null || lens.words.isNotEmpty) ListenableBuilder(listenable: lens, builder: (context, _) => Padding(
            padding: const EdgeInsets.symmetric(horizontal: Gaps.m, vertical: Gaps.xs),
            child: Wrap(spacing: Gaps.m, runSpacing: Gaps.xs, crossAxisAlignment: WrapCrossAlignment.center, alignment: WrapAlignment.spaceBetween, children: [
              Row(mainAxisSize: MainAxisSize.min, spacing: Gaps.s, children: [
                if (thing != null && closer.hasWall) ...[
                  Button('All files', sign: Signs.back, isLow: true, onPress: closer.back),
                  Flexible(child: Text(thing.thing.name!, maxLines: 1, overflow: TextOverflow.ellipsis, style: look.words(size: Fonts.calm, isCode: true))),
                ],
                Flexible(child: Text(lens.words, maxLines: 1, overflow: TextOverflow.ellipsis, style: soft)),
              ]),
              Wrap(spacing: Gaps.s, runSpacing: Gaps.xs, crossAxisAlignment: WrapCrossAlignment.center, children: [
                ...lens.tools(context),
                if (thing != null && thing.about.can.length > 1) Hint(
                  words: 'It is ${thing.about.words}: ${thing.about.why}.',
                  child: PickList(
                    words: 'Read it as', isLow: true, value: thing.about.kind, all: [for (final one in thing.about.can) Choice(one.kind, words: 'Read as ${one.words}')],
                    onPick: (kind) => closer.show(thing.thing.name, readAs: kind),
                  ),
                ),
              ]),
            ]),
          )),
          Expanded(child: ListenableBuilder(listenable: lens, builder: (context, _) => lens.stage(context))),
        ],
      ]),
    )));
  }
}

class _Soon extends StatelessWidget {
  const _Soon();

  @override
  Widget build(BuildContext context) => Row(spacing: Gaps.s, children: [
    Working(colour: Look.of(context).colours.soft), Text('Looking what is in it…', style: Look.of(context).words(size: Fonts.calm, colour: Look.of(context).colours.soft)),
  ]);
}

/// What one of the tabs around the stage shows.
class Around extends StatelessWidget {
  const Around(this.tab, {super.key, required this.closer});

  /// `Groups`, `Overview` or `Picked`.
  final String tab;
  final Closer closer;

  @override
  Widget build(BuildContext context) => ListenableBuilder(listenable: closer, builder: (context, _) {
    final lens = closer.lens;
    if (lens == null) return const SizedBox();
    return ListenableBuilder(listenable: lens, builder: (context, _) => switch (tab) {
      'Groups' => lens.groups(context), 'Overview' => lens.overview(context), _ => lens.picked(context),
    });
  });
}
