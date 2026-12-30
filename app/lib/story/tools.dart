// The buttons above a story. Whoever knows the signs of Markdown needs none of them.

import 'package:flutter/widgets.dart';

import '../look/theme.dart';
import '../look/wear.dart';
import '../parts/button.dart';
import '../parts/menu.dart';
import '../parts/popup.dart';
import '../state.dart';
import '../views/views.dart' hide Column;
import 'write.dart' as write;

class Tools extends StatefulWidget {
  const Tools({super.key, required this.state, required this.onChange, required this.onChart, required this.onPicture});
  final Project state;
  final ValueChanged<write.Way> onChange;
  final VoidCallback onChart;

  /// Lets somebody choose pictures. Without it, there is no button for that.
  final VoidCallback? onPicture;

  @override
  State<Tools> createState() => _ToolsState();
}

class _ToolsState extends State<Tools> {
  final _value = FocusNode();
  bool _isOpen = false;

  void _open(bool isOpen) => mounted ? setState(() => _isOpen = isOpen) : null;

  @override
  void dispose() {
    _value.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final Tools(:state, :onChange, :onChart, :onPicture) = widget;
    final look = Look.of(context);
    Widget button(String words, String hint, VoidCallback act, {String? about, TextStyle? style}) =>
        Button(words, isLow: true, hint: hint, about: about, style: style, onPress: act);
    final all = [
      for (final name in sourcesFor('value', state.steps ?? const []))
        // A table is only one if it has a single value.
        if (valueOf(sourceOf(name, state.steps!)!) case final found when found.is_ != 'wrong') (name: name, value: found.is_ == 'soon' ? 'no result yet' : found.words ?? 'empty'),
    ];
    return Semantics(
      container: true, explicitChildNodes: true, label: 'Write',
      child: Container(
        padding: const EdgeInsets.fromLTRB(Gaps.l, 0, Gaps.l, Gaps.s),
        decoration: BoxDecoration(border: Border(bottom: BorderSide(color: look.colours.edge, width: Shapes.line))),
        child: Wrap(spacing: Gaps.s, runSpacing: Gaps.xs, children: [
          button('Heading', 'A heading. Another click makes it smaller', () => onChange(write.heading)),
          button('B', 'Bold (Ctrl-B)', about: 'Bold (Ctrl-B)', style: const TextStyle(fontWeight: FontWeight.w700), () => onChange(write.bold)),
          button('I', 'Italic (Ctrl-I)', about: 'Italic (Ctrl-I)', style: const TextStyle(fontStyle: FontStyle.italic), () => onChange(write.italic)),
          button('List', 'Dots in front of the lines', () => onChange(write.list)),
          button('Link', 'A link (Ctrl-K)', () => onChange(write.link)),
          button('Equation', 'An equation, written as in LaTeX', () => onChange(write.equation)),
          Popup(
            title: 'Which value?', opener: _value, isOpen: _isOpen, onClose: () => _open(false),
            children: [
              if (all.isEmpty) const PopupWords(child: Text('No step gives a single value.')),
              for (final (:name, :value) in all) Item(name, isCode: true, more: value, onPress: () {
                _open(false);
                onChange(write.value(name));
              }),
            ],
            child: Button('Value', isLow: true, hint: 'The newest value of a result', isOpen: _isOpen, focus: _value, onPress: () => _open(!_isOpen)),
          ),
          button('Chart', 'A chart, a table or a picture of your results', onChart),
          if (onPicture != null) button('Picture', 'A picture from this computer. You can also paste one', onPicture),
        ]),
      ),
    );
  }
}
