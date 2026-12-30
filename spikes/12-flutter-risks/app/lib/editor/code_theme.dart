part of re_editor;

/// The colours of code: which file it is, whose ending says the language, and how each kind of part looks.
class CodeHighlightTheme {
  const CodeHighlightTheme({required this.file, required this.theme});

  final String file;
  final Map<String, TextStyle> theme;

  @override
  int get hashCode => Object.hash(file, theme.length);

  @override
  bool operator ==(Object other) => other is CodeHighlightTheme && other.file == file && mapEquals(other.theme, theme);
}
