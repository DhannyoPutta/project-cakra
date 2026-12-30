/// A place between two cells: before the cell in this column.
class CellOffset implements Comparable<CellOffset> {
  const CellOffset(this.x, this.y);
  final int x, y;

  @override
  int compareTo(CellOffset other) => y != other.y ? y.compareTo(other.y) : x.compareTo(other.x);

  @override
  String toString() => 'CellOffset($x, $y)';

  @override
  int get hashCode => Object.hash(x, y);

  @override
  bool operator ==(Object other) => other is CellOffset && x == other.x && y == other.y;
}
