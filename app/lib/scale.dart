// The line of weights: where the grades begin on it, and where each step stands. The terminal
// draws the same line (`weight_line` in `crates/cli/src/preflight.rs`).

import 'dart:math';

import 'state.dart';

/// It goes from 1 kB to 1 PB of work, in powers of ten. The grades begin at the limits of D20.
const _least = 3.0, _most = 15.0;
const _limits = [('light', _least, 9.0), ('medium', 9.0, 11.0), ('heavy', 11.0, 13.0), ('extreme', 13.0, _most)];

/// Each grade with its share of the line, from 0 to 1.
final List<({String grade, double width})> bands = [
  for (final (grade, from, to) in _limits) (grade: grade, width: (to - from) / (_most - _least)),
];

/// `at` goes from 0 at the left end to 1 at the right one.
typedef WeightMark = ({String name, String work, String grade, double at, bool isGuess, bool isHeaviest});

/// One for each step whose weight is known. The heaviest comes last, so it lies on top.
List<WeightMark> marksOf(List<Step> steps, String? heaviest) {
  final marks = [
    for (final step in steps)
      if (step.weight case final weight?)
        (
          name: step.name, work: weight.work, grade: weight.grade, at: _placeOf(weight.bytes),
          isGuess: weight.by == 'guess', isHeaviest: step.name == heaviest,
        ),
  ];
  return [...marks.where((mark) => !mark.isHeaviest), ...marks.where((mark) => mark.isHeaviest)];
}

double _placeOf(num bytes) => ((log(max(bytes, 1)) / ln10).clamp(_least, _most) - _least) / (_most - _least);
