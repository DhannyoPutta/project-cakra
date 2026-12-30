// The whole window: the grade on top, the cards, and below them the result, the code and the terminal.

import 'dart:async';
import 'dart:typed_data';
import 'dart:ui' as ui;

import 'package:flutter/widgets.dart';
import 'package:re_editor/re_editor.dart';

import 'cards.dart';
import 'look.dart' as look;
import 'parts.dart';
import 'scene.dart';
import 'server.dart';
import 'state.dart';

class _Line implements ShellLine {
  _Line(this.server);
  final Server server;
  @override
  Future<int> open(int columns, int rows) async => (await server.post('/terminal', {'columns': columns, 'rows': rows}))['shell'];
  @override
  Future<void> type(int shell, String text) => server.post('/terminal/keys', {'shell': shell, 'text': text});
  @override
  Future<void> resize(int shell, int columns, int rows) => server.post('/terminal/size', {'shell': shell, 'columns': columns, 'rows': rows});
  @override
  Stream<Map> hear((int, int)? spot) => server.shell(spot).map((one) => one.$2);
}

class Board extends StatefulWidget {
  const Board(this.server, {super.key, required this.onReady});
  final Server server;
  final VoidCallback onReady;

  @override
  State<Board> createState() => _BoardState();
}

class _BoardState extends State<Board> {
  final scene = Scene();
  late final shell = Shell(_Line(widget.server));
  final _pictures = <String, ui.Image>{};
  Map? state;
  String tab = 'Result';
  String? trouble, _step, _version, _file;
  Map? _rows;
  ui.Image? _large;
  CodeLineEditingController? _code;

  Server get server => widget.server;
  Map? get step => (state?['steps'] as List?)?.cast<Map>().where((step) => step['name'] == _step).firstOrNull;

  @override
  void initState() {
    super.initState();
    unawaited(_follow());
  }

  Future<void> _follow() async {
    while (mounted) {
      try {
        await for (final (name, data) in server.changes()) {
          if (name == 'state') _show(data);
          if (name == 'run' && state != null) {
            final standings = data['steps'] as Map;
            _show({
              ...state!, 'run': data['run'],
              'steps': [for (final Map step in state!['steps'] ?? []) {...step, 'standing': standings[step['name']] ?? step['standing']}],
            });
          }
        }
      } catch (error) {
        setState(() => trouble = '$error');
      }
      await Future<void>.delayed(const Duration(seconds: 1));
    }
  }

  void _show(Map now) {
    final isFirst = state == null;
    final before = step;
    setState(() => state = now);
    final cards = cardsOf(now, _pictures), wires = wiresOf(now);
    scene.show(cards, wires, tidy(cards, wires));
    if (isFirst) {
      WidgetsBinding.instance.addPostFrameCallback((_) => widget.onReady());
      _choose(now['overall']?['heaviest']?['step'] ?? cards.first.name);
    } else if ('${before?['results']} ${before?['old']} ${before?['rows']}' != '${step?['results']} ${step?['old']} ${step?['rows']}') {
      unawaited(_loadResult());
    }
    unawaited(_loadPictures());
  }

  Future<void> _loadPictures() async {
    for (final Map step in state!['steps'] ?? []) {
      final result = (step['results'] as List).cast<Map>().where((one) => one['shows'] == 'picture' && one['is_there'] == true).firstOrNull;
      final key = '${step['name']} ${step['standing']['ran_at']}';
      if (result == null || _pictures.containsKey(key)) continue;
      final image = await _imageOf(step['name'], result['name']);
      _pictures[key] = _pictures[step['name']] = image;
      _show(state!);
    }
  }

  Future<ui.Image> _imageOf(String step, String result) async =>
      decodeImageFromList(Uint8List.fromList(await server.bytes('/steps/${Uri.encodeComponent(step)}/file?result=${Uri.encodeComponent(result)}')));

  void _choose(String name) {
    if (name == _step) return;
    setState(() => _step = name);
    scene.choose(name);
    unawaited(_loadResult());
    unawaited(_loadCode());
  }

  Future<void> _loadResult() async {
    final now = step;
    final results = (now?['results'] as List? ?? []).cast<Map>().where((one) => one['is_there'] == true);
    final result = results.firstOrNull;
    Map? rows;
    ui.Image? large;
    if (result?['shows'] == 'rows') {
      rows = await server.get('/steps/${Uri.encodeComponent(now!['name'])}/rows?result=${Uri.encodeComponent(result!['name'])}&from=0&most=200');
    } else if (result?['shows'] == 'picture') {
      large = await _imageOf(now!['name'], result!['name']);
    }
    if (now?['name'] == _step && mounted) {
      setState(() {
        _rows = rows;
        _large = large;
      });
    }
  }

  Future<void> _loadCode() async {
    final name = _step!;
    final read = step?['kind'] == 'data' ? null : await server.get('/steps/${Uri.encodeComponent(name)}/code');
    if (name != _step || !mounted) return;
    setState(() {
      _file = read?['file'];
      _version = read?['version'];
      _code = read?['text'] == null ? null : codeOf(read['text']);
    });
  }

  Future<void> _save() => _do(() async {
    final written = await server.post('/steps/${Uri.encodeComponent(_step!)}/code', {'text': _code!.text, 'before': _version, 'other': null});
    if (written['version'] == null) throw 'Somebody else changed this file.';
    _version = written['version'];
  });

  Future<void> _do(Future<void> Function() what) async {
    try {
      await what();
      setState(() => trouble = null);
    } catch (error) {
      setState(() => trouble = '$error');
    }
  }

  Future<void> _run([String? step]) => _do(() => server.post('/run', {'step': step}));
  Future<void> _allow() => _do(() async {
    await server.post('/allow', {'id': state!['question']['id']});
    await server.post('/run', {'step': null});
  });

  @override
  Widget build(BuildContext context) {
    final now = state;
    if (now == null) return Center(child: Text(trouble ?? '', style: plain()));
    final overall = now['overall'] as Map?, heaviest = overall?['heaviest'] as Map?;
    final many = overall?['would_run'] ?? 0, isRunning = now['run'] != null, asks = now['question'] != null;
    final grade = overall?['grade'] as String?;
    return ColoredBox(
      color: look.page,
      child: Padding(
        padding: const EdgeInsets.all(8),
        child: Column(crossAxisAlignment: CrossAxisAlignment.stretch, spacing: 8, children: [
          Container(
            padding: const EdgeInsets.symmetric(horizontal: 16, vertical: 10), decoration: _box,
            child: Row(spacing: 8, children: [
              Text(now['name'] ?? '', style: plain(size: 15, weight: FontWeight.w600)),
              Text(overall?['words'] ?? '', style: plain(size: 15, colour: look.tones[grade ?? 'note']!, weight: FontWeight.w600)),
              Expanded(child: Text(heaviest == null ? '' : 'Heaviest: ${heaviest['step']}, ${heaviest['work']} of work.', style: plain(colour: look.soft))),
              if (trouble != null) Text(trouble!, style: plain(colour: look.wrong)),
              if (isRunning) Press('Stop', onPress: () => _do(() => server.post('/stop', {}))),
              Press(
                isRunning ? 'Running' : asks ? 'Allow and run' : many > 0 ? 'Run ${count(many, 'step')}' : 'Up to date',
                isMain: !isRunning && many > 0, onPress: isRunning || many == 0 ? null : asks ? _allow : _run,
              ),
            ]),
          ),
          Expanded(flex: 3, child: ClipRRect(borderRadius: BorderRadius.circular(8), child: BoardView(scene, onChoose: _choose))),
          Expanded(flex: 2, child: Container(decoration: _box, clipBehavior: Clip.antiAlias, child: _panel())),
        ]),
      ),
    );
  }

  static final _box = BoxDecoration(color: look.panel, borderRadius: BorderRadius.circular(8));

  Widget _panel() => Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
    SizedBox(
      height: 38,
      child: Row(children: [
        Padding(padding: const EdgeInsets.symmetric(horizontal: 16), child: Text(_step ?? '', style: plain(weight: FontWeight.w600))),
        for (final one in ['Result', 'Code', 'Terminal'])
          Semantics(
            button: true, selected: tab == one,
            child: GestureDetector(
              onTap: () => setState(() => tab = one),
              child: Container(
                height: 38, padding: const EdgeInsets.symmetric(horizontal: 12), alignment: Alignment.center,
                decoration: BoxDecoration(border: Border(bottom: BorderSide(width: 2, color: tab == one ? look.mainBlue : look.panel))),
                child: Text(one, style: plain(colour: tab == one ? look.text : look.soft)),
              ),
            ),
          ),
      ]),
    ),
    Expanded(
      child: switch (tab) {
        'Terminal' => ShellView(shell),
        'Code' => _code == null ? const SizedBox() : Editor(key: ValueKey(_step), file: _file ?? '', code: _code!, onSave: _save),
        _ => _large != null
            ? Padding(padding: const EdgeInsets.all(12), child: RawImage(image: _large, fit: BoxFit.contain, filterQuality: FilterQuality.medium))
            : _rows != null ? Rows(_rows!) : Center(child: Text('No result yet.', style: plain(colour: look.soft))),
      },
    ),
  ]);
}
