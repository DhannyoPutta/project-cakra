// Where everything of a chart is, in pixels, and what the pointer can find there. Knows nothing of
// widgets.

import 'dart:async';

import '../../core/door.dart';
import 'bands.dart';
import 'below.dart';
import 'calendar.dart';
import 'closer.dart';
import 'falls.dart';
import 'field.dart';
import 'figure.dart';
import 'fits.dart';
import 'forest.dart';
import 'grid.dart';
import 'hills.dart';
import 'joins.dart';
import 'lengths.dart';
import 'moves.dart';
import 'network.dart';
import 'pairs.dart';
import 'panels.dart';
import 'paper.dart';
import 'ranks.dart';
import 'ridges.dart';
import 'ring.dart';
import 'sankey.dart';
import 'scaled.dart';
import 'stages.dart';
import 'swarms.dart';
import 'threads.dart';
import 'tiles.dart';
import 'timeline.dart';
import 'tree.dart';
import 'words.dart';

typedef Spot = ({double x, double y});
typedef Box = ({double x, double y, double wide, double high});

/// The middle of its upper edge, where the box with the values stands beside it.
Spot topOf(Box box) => (x: box.x + box.wide / 2, y: box.y);
Box boxAt(double x, double y, double wide, double high) => (x: x, y: y, wide: wide, high: high);

/// Colours are names of the theme or have six digits (`Paper.show`).
sealed class Shape {
  const Shape();
}

/// One with a path as SVG writes it. `kind` says how it is drawn (`drawing.dart`).
class Drawn extends Shape {
  const Drawn(this.kind, this.path, {this.colour = '', this.thick, this.window, this.isThin = false});
  final String kind, path, colour;
  final double? thick;

  /// So thin that it shares pixels with others beside it.
  final bool isThin;

  /// Nothing of it is drawn outside.
  final Box? window;
}

class CellShape extends Shape {
  const CellShape(this.box, this.paint, this.words);
  final Box box;
  final Filled paint;
  final List<String> words;
}

/// So many points that single ones cannot be told apart, as x and y in turn.
class Cloud extends Shape {
  const Cloud(this.colour, this.spots);
  final String colour;
  final List<double> spots;
}

/// Many cells without room between them: the edges of the columns from left to right, those of the
/// rows from the lowest on, and the colours column by column.
class FieldShape extends Shape {
  const FieldShape(this.across, this.up, this.fills);
  final List<double> across, up;
  final List<String> fills;
}

class Label {
  const Label(this.x, this.y, this.words, this.anchor, {this.isClear = false, this.isOver = false, this.ink, this.isCalm = false});
  final double x, y;
  final String words;

  /// `start`, `middle` or `end`.
  final String anchor;

  /// As strong as the words of the app. The others are soft.
  final bool isClear;

  /// Can lie on a mark, and has an edge to be read there too.
  final bool isOver;

  /// On something with a colour: one that is easy to read there.
  final String? ink;

  /// Not as strong as others there.
  final bool isCalm;

  Label movedBy(double x) => Label(this.x + x, y, words, anchor, isClear: isClear, isOver: isOver, ink: ink, isCalm: isCalm);
}

/// What is drawn again to show which one it is.
sealed class Chosen {
  const Chosen();
}

class ChosenPlace extends Chosen {
  const ChosenPlace(this.spots);
  final List<({double x, double y, String colour})> spots;
}

class ChosenBox extends Chosen {
  const ChosenBox(this.box);
  final Box box;
}

class ChosenPath extends Chosen {
  const ChosenPath(this.path);
  final String path;
}

class ChosenDot extends Chosen {
  const ChosenDot(this.colour);
  final String colour;
}

/// The rest of the chart gets dark.
class ChosenLit extends Chosen {
  const ChosenLit(this.shapes, this.labels);
  final List<Shape> shapes;
  final List<Label> labels;
}

/// Something that the pointer or the arrow keys can choose. What it says and looks like is worked
/// out only then.
class Hit {
  Hit({this.area, required this.at, required this.choose, required this.tell, this.on, this.far, this.isIn, this.isBelow, this.row});

  /// Where the pointer means it. Without one, it is a dot, and the nearest one counts.
  final Box? area;

  /// Whether the pointer is on it, if it has a size and is no box. Of several, the smallest counts.
  final ({double size, bool Function(double x, double y) has})? on;

  /// How far away it is from the pointer, if it is a line. Without it, its place counts.
  final double Function(double x, double y)? far;

  /// Whether it is there too, if it is not the whole box.
  final bool Function(double x, double y)? isIn;

  /// Where the box with the values stands beside it.
  final Spot at;

  /// The box stands below it, because what matters is above.
  final bool Function()? isBelow;
  final Chosen Function() choose;
  late final Chosen chosen = choose();
  final Told Function() tell;

  /// The two numbers of its row, if it stands for a single one.
  final Point? row;
}

/// Gives what else a row has.
typedef AskRow = Future<List<Said>> Function(Point row, Signal signal);

/// What a drawn line stands for, above the chart. It is so wide and 10 high.
typedef PlotKey = ({double wide, String path, String colour, String words, bool isDashed});

/// All of a chart, or why there is none.
sealed class Drawing {
  const Drawing();
}

class Empty extends Drawing {
  const Empty(this.why);
  final String why;
}

const nothing = Empty('There is nothing to draw yet, because no row has a number.');

class Plot extends Drawing {
  Plot({
    required this.width, required this.height, double? right, this.top = 0, double? bottom, this.lines = const [], this.labels = const [], required this.shapes,
    this.window, this.opacity, this.partOf, this.key, this.says, required this.hits, this.reach = Reach.dot, List<Said> Function()? newest,
  }) : right = right ?? width, bottom = bottom ?? height, newest = newest ?? _none;

  final double width, height;

  /// Where the lines across end.
  final double right, top, bottom;

  /// How high each line across is.
  final List<double> lines;
  final List<Label> labels;
  final List<Shape> shapes;

  /// Nothing is drawn outside of it, if somebody chose where the scales end.
  final Box? window;
  final double? opacity;

  /// What is between two places from left to right, to look at only that. Nothing if that is
  /// everything or almost nothing.
  final Part? Function(double one, double other)? partOf;
  final PlotKey? key;

  /// What nobody could see otherwise, such as where the axes end. Stands below the title.
  final String? says;

  /// Worked out only when somebody comes near.
  final List<Hit> Function() hits;

  /// So near a dot has to be to count, in pixels.
  final double reach;

  /// What the line below says if the figure does not.
  final List<Said> Function() newest;
  static List<Said> _none() => const [];
}

/// Points of a line stand farther apart than those of a cloud.
abstract final class Reach {
  static const dot = 14.0, line = 40.0;
}

/// `hidden` are the series that somebody left out. `now` is for the line of today.
Drawing plotOf(Chart chart, Paper paper, double width, double usual, {Set<int> hidden = const {}, DateTime? now}) {
  final height = chart.finish.height ?? usual;
  final marks = [for (final mark in chart.marks) if (!mark.hasSeries || !hidden.contains(mark.series)) mark];
  final own = chart.withMarks(marks);
  final cells = marks.where((mark) => mark.is_ == 'cells').firstOrNull;
  if (cells != null) return gridOf(chart, cells, paper, width);
  for (final mark in marks) {
    final drawing = switch (mark.is_) {
      'lengths' || 'drops' => lengthsOf(own, paper, width),
      'stages' => stagesOf(chart, mark, paper, width),
      'moves' => movesOf(chart, mark, paper, width),
      'estimates' => forestOf(chart, mark, paper, width),
      'streams' => sankeyOf(chart, mark, paper, width, height),
      'falls' => fallsOf(chart, mark, paper, width, height),
      'slices' => ringOf(chart, mark, paper, width, height),
      'joins' => joinsOf(own, mark, paper, width),
      'links' => networkOf(chart, mark, paper, width),
      'tree' => treeOf(chart, mark, paper, width),
      'tiles' => tilesOf(chart, mark, paper, width, height),
      'bands' => bandsOf(chart, mark, paper, width, height),
      'pairs' => pairsOf(chart, mark, paper, width),
      'days' => calendarOf(chart, mark, paper, width),
      'ridges' => ridgesOf(chart, mark, paper, width),
      'ranks' => ranksOf(own, paper, width),
      'fit' => fitsOf(own, paper, width),
      'swarms' => swarmsOf(chart, mark, paper, width),
      'field' => fieldOf(chart, mark, paper, width, height),
      'hills' => hillsOf(chart, mark, paper, width, height),
      'spans' => timelineOf(own, paper, width, now ?? DateTime.now()),
      _ => null,
    };
    if (drawing != null) return drawing;
  }
  if (chart.isBelow) return belowOfEach(own, paper, width, height);
  if (marks.any((mark) => mark.is_ == 'threads')) return threadsOf(own, paper, width, height);
  if (chart.isSplit) return panelsOf(chart, paper, width);
  return scaledOf(own, paper, width, height);
}
