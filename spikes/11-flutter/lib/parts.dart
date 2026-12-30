// Small parts: buttons, tabs, a table, an editor with search and a terminal.

import 'dart:async';
import 'dart:convert';

import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';
import 'package:re_editor/re_editor.dart';
import 'package:re_highlight/languages/bash.dart';
import 'package:re_highlight/languages/python.dart';
import 'package:re_highlight/languages/sql.dart';
import 'package:xterm/xterm.dart';

import 'look.dart' as look;

TextStyle plain({double size = 13, Color colour = look.text, FontWeight weight = FontWeight.w400, bool isCode = false}) => TextStyle(
  fontFamily: isCode ? look.code : look.words, fontFamilyFallback: isCode ? look.otherCode : null,
  fontSize: size, color: colour, fontWeight: weight, height: 20 / 13, decoration: TextDecoration.none,
);

class Press extends StatefulWidget {
  const Press(this.words, {super.key, this.onPress, this.isMain = false});
  final String words;
  final VoidCallback? onPress;
  final bool isMain;

  @override
  State<Press> createState() => _PressState();
}

class _PressState extends State<Press> {
  bool _isOver = false;

  @override
  Widget build(BuildContext context) {
    final Press(:words, :onPress, :isMain) = widget;
    final back = onPress == null ? look.off : isMain ? look.mainBlue : _isOver ? look.hover : look.card;
    return Semantics(
      button: true, enabled: onPress != null,
      child: MouseRegion(
        cursor: onPress == null ? MouseCursor.defer : SystemMouseCursors.click,
        onEnter: (_) => setState(() => _isOver = true), onExit: (_) => setState(() => _isOver = false),
        child: GestureDetector(
          onTap: onPress,
          child: Container(
            height: 30, padding: const EdgeInsets.symmetric(horizontal: 12), alignment: Alignment.center,
            decoration: BoxDecoration(color: back, borderRadius: BorderRadius.circular(6), border: isMain ? null : Border.all(color: look.edge)),
            child: Text(words, style: plain(colour: onPress == null ? look.onOff : isMain ? look.onMain : look.text, weight: isMain ? FontWeight.w600 : FontWeight.w400)),
          ),
        ),
      ),
    );
  }
}

/// The rows of a result. Only those that show are built.
class Rows extends StatelessWidget {
  const Rows(this.table, {super.key});
  final Map table;

  @override
  Widget build(BuildContext context) {
    final columns = (table['columns'] as List).cast<Map>(), rows = (table['rows'] as List).cast<List>();
    Widget line(List cells, {bool isHead = false}) => Container(
      height: 28, decoration: const BoxDecoration(border: Border(bottom: BorderSide(color: look.rowEdge))),
      child: Row(children: [
        for (final cell in cells)
          SizedBox(width: 150, child: Padding(padding: const EdgeInsets.only(left: 12), child: Text('${cell ?? ''}', maxLines: 1, overflow: TextOverflow.ellipsis, style: plain(isCode: !isHead, size: 12.5, colour: isHead ? look.soft : look.text)))),
      ]),
    );
    return Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
      line([for (final column in columns) column['name']], isHead: true),
      Expanded(child: ListView.builder(itemCount: rows.length, itemExtent: 28, itemBuilder: (_, i) => line(rows[i]))),
    ]);
  }
}

CodeLineEditingController codeOf(String text) => CodeLineEditingController.fromText(text);

class Editor extends StatelessWidget {
  const Editor({super.key, required this.file, required this.code, required this.onSave, this.focus});
  final String file;
  final CodeLineEditingController code;
  final VoidCallback onSave;
  final FocusNode? focus;

  @override
  Widget build(BuildContext context) {
    final mode = switch (file.split('.').last) { 'sql' => ('sql', langSql), 'py' => ('python', langPython), _ => ('bash', langBash) };
    const words = TextStyle(color: look.codeWord), texts = TextStyle(color: look.codeText), numbers = TextStyle(color: look.codeNumber);
    return CodeEditor(
      controller: code, focusNode: focus, autofocus: false, wordWrap: false, autocompleteSymbols: false,
      style: CodeEditorStyle(
        fontSize: 12.5, fontFamily: look.code, fontFamilyFallback: look.otherCode, fontHeight: 1.6,
        textColor: look.text, backgroundColor: look.panel, cursorColor: look.text, cursorLineColor: look.card,
        selectionColor: look.mainBlue.withValues(alpha: 0.4), highlightColor: look.tones['note']!.withValues(alpha: 0.3),
        codeTheme: CodeHighlightTheme(
          languages: {mode.$1: CodeHighlightThemeMode(mode: mode.$2)},
          theme: const {
            'keyword': words, 'operator': TextStyle(), 'type': words, 'built_in': TextStyle(), 'string': texts, 'number': numbers, 'literal': numbers,
            'comment': TextStyle(color: look.soft, fontStyle: FontStyle.italic),
          },
        ),
      ),
      indicatorBuilder: (context, controller, chunks, notifier) => Padding(
        padding: const EdgeInsets.only(left: 12, right: 8),
        child: DefaultCodeLineNumber(controller: controller, notifier: notifier, textStyle: plain(isCode: true, size: 12.5, colour: look.lineNumber), focusedTextStyle: plain(isCode: true, size: 12.5)),
      ),
      findBuilder: (context, find, isReadOnly) => _Find(find),
      shortcutOverrideActions: {CodeShortcutSaveIntent: CallbackAction<CodeShortcutSaveIntent>(onInvoke: (_) => onSave())},
    );
  }
}

class _Find extends StatelessWidget implements PreferredSizeWidget {
  const _Find(this.find);
  final CodeFindController find;

  @override
  Size get preferredSize => Size.fromHeight(find.value == null ? 0 : 40);

  @override
  Widget build(BuildContext context) => find.value == null
      ? const SizedBox.shrink()
      : CallbackShortcuts(
          bindings: {const SingleActivator(LogicalKeyboardKey.escape): find.close, const SingleActivator(LogicalKeyboardKey.enter): find.nextMatch},
          child: Container(
          height: 40, color: look.card, padding: const EdgeInsets.symmetric(horizontal: 12),
          child: Row(children: [
            Text('Search', style: plain(colour: look.soft)), const SizedBox(width: 8),
            SizedBox(width: 220, child: EditableText(controller: find.findInputController, focusNode: find.findInputFocusNode, style: plain(isCode: true), cursorColor: look.text, backgroundCursorColor: look.soft)),
            Text(find.value!.result == null ? 'nothing found' : '${find.value!.result!.index + 1} of ${find.value!.result!.matches.length}', style: plain(colour: look.soft)),
            const SizedBox(width: 8), Press('Next', onPress: find.nextMatch), const SizedBox(width: 8), Press('Close', onPress: find.close),
          ]),
        ));
}

const _colours = TerminalTheme(
  cursor: Color(0xffd2d2d2), selection: Color(0x663987e5), foreground: Color(0xffd2d2d2), background: Color(0xff181818),
  black: Color(0xff262626), red: Color(0xffe75a54), green: Color(0xff4fae62), yellow: Color(0xffe0b93f), blue: Color(0xff5b9dec),
  magenta: Color(0xffb98ae0), cyan: Color(0xff55b8b8), white: Color(0xffd2d2d2), brightBlack: Color(0xff8a8a8a), brightRed: Color(0xfff07a75),
  brightGreen: Color(0xff72c783), brightYellow: Color(0xffeccb66), brightBlue: Color(0xff82b5f2), brightMagenta: Color(0xffcda8eb),
  brightCyan: Color(0xff7dd0d0), brightWhite: Color(0xffffffff),
  searchHitBackground: Color(0xffe0b93f), searchHitBackgroundCurrent: Color(0xffe8794c), searchHitForeground: Color(0xff000000),
);

/// What a shell needs: the calls of the server, or something made up in a test.
abstract interface class ShellLine {
  Future<int> open(int columns, int rows);
  Future<void> type(int shell, String text);
  Future<void> resize(int shell, int columns, int rows);
  Stream<Map> hear((int, int)? spot);
}

/// Keeps the shell of the project while its tab does not show.
class Shell {
  /// The newest one, for a test that wants to read all of it.
  static Shell? last;


  Shell(this.line) {
    last = this;
    terminal.onOutput = _type;
    terminal.onResize = (columns, rows, _, _) {
      if (_shell == null) {
        unawaited(_go(columns, rows));
      } else {
        unawaited(line.resize(_shell!, columns, rows).catchError((_) {}));
      }
    };
  }

  final ShellLine line;
  final terminal = Terminal(maxLines: 12000);
  final controller = TerminalController();
  int? _shell;
  bool _isPast = false, _isGoing = false;
  Future<void> _last = Future.value();

  void _type(String text) {
    final shell = _shell;
    // What a program asked long ago gets no answer now.
    if (shell == null || _isPast) return;
    _last = _last.then((_) => line.type(shell, text)).catchError((_) {});
  }

  Future<void> _go(int columns, int rows) async {
    if (_isGoing) return;
    _isGoing = true;
    _shell = await line.open(columns, rows);
    // A piece can end inside of a letter.
    final letters = StreamController<List<int>>();
    letters.stream.transform(const Utf8Decoder(allowMalformed: true)).listen(terminal.write);
    await for (final said in line.hear(null)) {
      _isPast = said['is_past'];
      letters.add(latin1.encode(said['text']));
      if (_isPast) await Future<void>.delayed(Duration.zero);
      _isPast = false;
    }
  }
}

class ShellView extends StatelessWidget {
  /// One of the two ways of the package to hear the keyboard. The other one also takes letters that a
  /// system puts together, such as those of Chinese.
  static bool onlyKeys = false;

  const ShellView(this.shell, {super.key, this.focus});
  final Shell shell;
  final FocusNode? focus;

  KeyEventResult _key(FocusNode node, KeyEvent event) {
    final keys = HardwareKeyboard.instance;
    if (event is KeyUpEvent || !keys.isControlPressed || keys.isShiftPressed || keys.isAltPressed) return KeyEventResult.ignored;
    if (event.logicalKey == LogicalKeyboardKey.keyC && shell.controller.selection != null) {
      Clipboard.setData(ClipboardData(text: shell.terminal.buffer.getText(shell.controller.selection!)));
      shell.controller.clearSelection();
      return KeyEventResult.handled;
    }
    if (event.logicalKey == LogicalKeyboardKey.keyV) {
      Clipboard.getData('text/plain').then((data) => data?.text == null ? null : shell.terminal.paste(data!.text!));
      return KeyEventResult.handled;
    }
    return KeyEventResult.ignored;
  }

  @override
  Widget build(BuildContext context) => TerminalView(
    shell.terminal, controller: shell.controller, focusNode: focus, theme: _colours, onKeyEvent: _key, hardwareKeyboardOnly: onlyKeys, padding: const EdgeInsets.fromLTRB(12, 4, 4, 4),
    textStyle: TerminalStyle(fontSize: 13, fontFamily: look.code, fontFamilyFallback: look.otherCode),
  );
}
