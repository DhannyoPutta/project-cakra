// Windows is told where a sentence changed, but not that it has to be read out. So this calls out
// each `liveRegion` that is new or says something else. Other systems do that by themselves.

import 'dart:async';

import 'package:flutter/rendering.dart';
import 'package:flutter/widgets.dart';

import '../parts/press.dart' show isToldLess;

class Aloud {
  SemanticsOwner? _owner;

  /// What each of them said last, by its number. `null` until somebody looked the first time.
  Map<int, String>? _said;
  bool _isOver = false;

  /// Costs nothing until a screen reader comes.
  void begin() {
    if (!isToldLess) return;
    SemanticsBinding.instance.addSemanticsEnabledListener(_follow);
    _follow();
  }

  void end() {
    _isOver = true;
    SemanticsBinding.instance.removeSemanticsEnabledListener(_follow);
    _owner?.removeListener(_look);
    _owner = null;
  }

  /// There is another tree each time that a screen reader comes, and only after a frame.
  void _follow() => WidgetsBinding.instance
    ..addPostFrameCallback((_) {
      final now = RendererBinding.instance.renderViews.firstOrNull?.owner?.semanticsOwner;
      if (_isOver || now == _owner) return;
      _owner?.removeListener(_look);
      _owner = now?..addListener(_look);
      _said = null;
      _look();
    })
    ..ensureVisualUpdate();

  void _look() {
    final now = <int, String>{}, before = _said;
    bool visit(SemanticsNode node) {
      if (node.flagsCollection.isLiveRegion) now[node.id] = node.getSemanticsData().label;
      node.visitChildren(visit);
      return true;
    }
    final root = _owner?.rootSemanticsNode;
    if (root == null) return;
    visit(root);
    _said = now;
    if (before == null) return;
    for (final MapEntry(key: id, value: words) in now.entries) {
      if (words.isNotEmpty && words != before[id]) {
        unawaited(SemanticsService.sendAnnouncement(RendererBinding.instance.renderViews.first.flutterView, words, TextDirection.ltr));
      }
    }
  }
}
