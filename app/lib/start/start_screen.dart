// What shows while no project is open: three ways to begin, the projects from before, and examples.

import 'dart:async';

import 'package:flutter/widgets.dart';

import '../core/door.dart';
import '../core/server.dart';
import '../core/teller.dart' show Say;
import '../look/theme.dart';
import '../look/wear.dart';
import '../parts/button.dart';
import '../parts/message.dart';
import '../parts/panel.dart';
import '../parts/press.dart';
import '../parts/scrolled.dart';
import 'making.dart';
import 'pipe.dart';

typedef _Example = ({String name, String title, String about, String kind, List<List<String>> columns, List<(String, String)> wires});

/// The core has their files (`making.rs`), and they are in `examples`.
const _examples = <_Example>[
  (
    name: 'cafe', title: 'Café', about: 'How many cups will be sold next week?', kind: 'SQL and Python',
    columns: [['sales'], ['daily'], ['', 'forecast'], ['chart', 'shopping']],
    wires: [('sales', 'daily'), ('daily', 'forecast'), ('daily', 'chart'), ('forecast', 'chart'), ('forecast', 'shopping')],
  ),
  (
    name: 'restock', title: 'Restock', about: 'If something runs low, make a list. If not, say so.', kind: 'A choice: yes or no',
    columns: [['stock'], ['low_stock'], ['order_list', 'all_good'], ['message']],
    wires: [('stock', 'low_stock'), ('low_stock', 'order_list'), ('low_stock', 'all_good'), ('order_list', 'message'), ('all_good', 'message')],
  ),
  (
    name: 'taxi', title: 'Taxi', about: 'Where do the long trips begin?', kind: 'Only SQL',
    columns: [['trips'], ['long_trips', 'zones'], ['by_zone']],
    wires: [('trips', 'long_trips'), ('long_trips', 'by_zone'), ('zones', 'by_zone')],
  ),
];

class StartScreen extends StatefulWidget {
  const StartScreen({super.key, required this.door, required this.making, required this.say, required this.onNew, required this.chooseFolder});
  final Door door;
  final Making making;
  final Say say;

  /// Opens the small window for a new project.
  final VoidCallback onNew;
  final Future<void> Function() chooseFolder;

  @override
  State<StartScreen> createState() => _StartScreenState();
}

class _StartScreenState extends State<StartScreen> {
  /// So many fit beside the three ways. The + of the tabs has all.
  static const _most = 4;
  List<Json> _known = const [];

  @override
  void initState() {
    super.initState();
    unawaited(_look());
  }

  Future<void> _look() async {
    try {
      final known = await fetchKnown(widget.door);
      if (mounted) setState(() => _known = known);
    } on Object {
      // Then there is only what one can begin. If the core is gone, the app says so above.
    }
  }

  Future<void> _try(Future<void> Function() work) async {
    try {
      await work();
    } on Object catch (error) {
      widget.say(wordsOf(error));
    }
  }

  @override
  Widget build(BuildContext context) => ListenableBuilder(listenable: widget.making, builder: (context, _) => Scrolled.one(
    about: 'Start', padding: const EdgeInsets.only(bottom: Gaps.l),
    Center(child: ConstrainedBox(constraints: const BoxConstraints(maxWidth: 980), child: LayoutBuilder(builder: (context, room) => Column(
      crossAxisAlignment: CrossAxisAlignment.stretch, children: [
        _begin(Look.of(context), isWide: room.maxWidth >= 760),
        const SizedBox(height: Gaps.xl),
        ..._all(Look.of(context), isWide: room.maxWidth >= 860),
      ],
    )))),
  ));

  Widget _begin(Look look, {required bool isWide}) {
    final making = widget.making, problem = making.problem, isBusy = making.isSending;
    final ways = Column(crossAxisAlignment: CrossAxisAlignment.stretch, spacing: Gaps.s, children: [
      Semantics(header: true, child: Text('Start', style: look.words(size: Fonts.heading, weight: Fonts.strong))),
      const SizedBox(height: Gaps.xs),
      _Way(
        'Begin with a file', about: making.what == ofFile ? 'The file is copied into a new project…' : 'A table, pictures, sound, a log: pick it and look at it at once',
        sign: Signs.data, isMain: true, isOff: isBusy, onCancel: making.what == ofFile ? making.cancel : null, onPress: () => unawaited(making.beginWithFile()),
      ),
      _Way('New project', about: 'An empty canvas in a folder of its own', sign: Signs.add, isOff: isBusy, onPress: widget.onNew),
      _Way('Open a project', about: 'A folder that has a cakrawala.toml', sign: Signs.folder, isOff: isBusy, onPress: () => unawaited(_try(widget.chooseFolder))),
      if (problem != null && problem.what != ofWindow) Message(kind: 'wrong', isSaid: true, child: Text(problem.why)),
    ]);
    final earlier = _known.isEmpty ? null : Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
      Padding(
        padding: const EdgeInsets.only(left: Gaps.m, bottom: Gaps.m),
        child: Semantics(header: true, child: Text('Earlier', style: look.words(size: Fonts.title, line: Fonts.heading * Fonts.height, weight: Fonts.strong))),
      ),
      for (final one in _known.take(_most))
        _Earlier(one['name'], folder: one['folder'], onPress: () => unawaited(_try(() => openKnown(widget.door, one['id'])))),
    ]);
    return Panel(
      padding: const EdgeInsets.all(Gaps.xl),
      child: earlier == null ? ways : isWide
          ? Row(crossAxisAlignment: CrossAxisAlignment.start, spacing: Gaps.xl, children: [Expanded(flex: 5, child: ways), Expanded(flex: 4, child: earlier)])
          : Column(crossAxisAlignment: CrossAxisAlignment.stretch, spacing: Gaps.xl, children: [ways, earlier]),
    );
  }

  List<Widget> _all(Look look, {required bool isWide}) {
    final making = widget.making;
    final all = [
      for (final one in _examples)
        _ExampleCard(one, isBeside: isWide, isOff: making.isSending, isWorking: making.what == one.name, onPress: () => unawaited(making.example(one.name))),
    ];
    return [
      Padding(padding: const EdgeInsets.only(bottom: Gaps.m), child: Wrap(spacing: Gaps.m, crossAxisAlignment: WrapCrossAlignment.center, children: [
        Semantics(header: true, child: Text('Examples', style: look.words(size: Fonts.title, weight: Fonts.strong))),
        Text('A copy is made for you, so you can change everything.', style: look.words(size: Fonts.calm, colour: look.colours.soft)),
      ])),
      if (isWide)
        IntrinsicHeight(child: Row(crossAxisAlignment: CrossAxisAlignment.stretch, spacing: Gaps.l, children: [for (final one in all) Expanded(child: one)]))
      else
        for (final one in all) Padding(padding: const EdgeInsets.only(bottom: Gaps.l), child: one),
    ];
  }
}

/// One way to begin: a large button with a sentence.
class _Way extends StatelessWidget {
  const _Way(this.words, {required this.about, required this.sign, required this.onPress, this.isMain = false, this.isOff = false, this.onCancel});
  final String words, about, sign;
  final VoidCallback onPress;
  final bool isMain, isOff;

  /// It is at work, and this ends that.
  final VoidCallback? onCancel;

  @override
  Widget build(BuildContext context) => onCancel != null ? _inside(context, isOver: false)
      : Press(about: '$words. $about', onPress: onPress, isOff: isOff, isFirst: isMain, builder: (context, now) => _inside(context, isOver: now.isOver));

  Widget _inside(BuildContext context, {required bool isOver}) {
    final look = Look.of(context), colours = look.colours, isWorking = onCancel != null, isStill = isOff && !isWorking;
    return Container(
      padding: const EdgeInsets.symmetric(horizontal: Gaps.l, vertical: Gaps.s),
      decoration: BoxDecoration(
        color: isOver && !isOff ? colours.hover : colours.card, borderRadius: BorderRadius.circular(Shapes.roundButton),
        border: Border.all(color: isMain && !isStill ? colours.main : colours.edge, width: Shapes.line),
      ),
      child: Row(spacing: Gaps.l, children: [
        if (isWorking) Working(colour: colours.main, size: 18) else Shape(sign, size: 18, colour: isStill ? colours.onOff : colours.main),
        Expanded(child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
          Text(words, style: look.words(line: Fonts.line, weight: Fonts.strong, colour: isStill ? colours.onOff : null)),
          Text(about, style: look.words(size: Fonts.small, line: Fonts.lineSmall, colour: isStill ? colours.onOff : colours.soft)),
        ])),
        if (onCancel case final onCancel?) Button('Cancel', isFirst: true, onPress: onCancel),
      ]),
    );
  }
}

class _Earlier extends StatelessWidget {
  const _Earlier(this.name, {required this.folder, required this.onPress});
  final String name, folder;
  final VoidCallback onPress;

  @override
  Widget build(BuildContext context) => Press(
    about: '$name $folder', onPress: onPress, ring: -Shapes.focus,
    builder: (context, now) {
      final look = Look.of(context);
      return Container(
        padding: const EdgeInsets.symmetric(horizontal: Gaps.m, vertical: 5),
        decoration: BoxDecoration(color: now.isOver ? look.colours.hover : null, borderRadius: BorderRadius.circular(Shapes.roundButton)),
        child: Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
          Text(name, maxLines: 1, overflow: TextOverflow.ellipsis, style: look.words(size: Fonts.name, line: Fonts.line, weight: Fonts.strong)),
          Text(folder, maxLines: 1, overflow: TextOverflow.ellipsis, style: look.words(size: Fonts.small, line: Fonts.lineSmall, isCode: true, colour: look.colours.soft)),
        ]),
      );
    },
  );
}

class _ExampleCard extends StatelessWidget {
  const _ExampleCard(this.one, {required this.isBeside, required this.isOff, required this.isWorking, required this.onPress});
  final _Example one;
  final bool isOff, isWorking;

  /// Others stand beside it, and all are as high as the highest.
  final bool isBeside;
  final VoidCallback onPress;

  @override
  Widget build(BuildContext context) {
    final look = Look.of(context), colours = look.colours;
    return Panel(padding: const EdgeInsets.all(Gaps.m), child: Column(crossAxisAlignment: CrossAxisAlignment.stretch, mainAxisSize: MainAxisSize.min, children: [
      Container(
        height: 112, padding: const EdgeInsets.all(Gaps.m),
        decoration: BoxDecoration(color: look.canvas.back, borderRadius: BorderRadius.circular(Shapes.round)),
        child: Pipe(columns: one.columns, wires: one.wires),
      ),
      Padding(padding: const EdgeInsets.fromLTRB(Gaps.xs, Gaps.m, Gaps.xs, Gaps.m), child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
        Text(one.title, style: look.words(line: Fonts.line, weight: Fonts.strong)),
        Text(one.about, style: look.words(size: Fonts.calm, line: Fonts.line, colour: colours.soft)),
      ])),
      if (isBeside) const Spacer(),
      Padding(padding: const EdgeInsets.only(left: Gaps.xs), child: Row(children: [
        Expanded(child: Text(one.kind, style: look.words(size: Fonts.small, line: Fonts.lineSmall, colour: colours.soft))),
        Button('Open', about: 'Open the example ${one.title}', isOff: isOff, isWorking: isWorking, onPress: onPress),
      ])),
    ]));
  }
}
