import 'package:cakrawala_app/parts/days.dart';
import 'package:flutter_test/flutter_test.dart';

void main() {
  test('a day is found at the beginning of a text, if there is such a day', () {
    expect(dayIn('2026-03-31'), '2026-03-31');
    expect(dayIn(' 2026-03-31 08:15'), '2026-03-31');
    for (final wrong in ['', '2026-03', '2026-02-30', '2026-13-01', 'soon']) {
      expect(dayIn(wrong), null, reason: wrong);
    }
  });

  test('days and months go on over the end of a year', () {
    expect(moved('2026-12-31', 1), '2027-01-01');
    expect(moved('2024-03-01', -1), '2024-02-29');
    expect([monthAfter('2026-12', 1), monthAfter('2026-01', -1), monthAfter('0099-12', 1)], ['2027-01', '2025-12', '0100-01']);
    expect(inMonth('2026-01-31', '2026-02'), '2026-02-28');
    expect(inMonth('2026-01-12', '2026-02'), '2026-02-12');
  });

  test('the calendar ends at the first and the last day that has a name of its own', () {
    expect([moved('9999-12-31', 1), moved('9999-12-30', 7), moved('0001-01-01', -1)], ['9999-12-31', '9999-12-31', '0001-01-01']);
    expect([monthAfter('9999-12', 1), monthAfter('0001-01', -1), monthAfter('9999-11', 1)], ['9999-12', '0001-01', '9999-12']);
    expect([inMonth('9999-12-31', '9999-12'), inMonth('9999-12-31', '9999-11')], ['9999-12-31', '9999-11-30']);
    for (final month in ['9999-12', '0001-01']) {
      final all = weeksOf(month);
      expect(all.where((day) => day.startsWith(month)).length, 31);
      expect(all.toSet().length, all.length);
      expect(all.every((day) => dayIn(day) == day), isTrue, reason: '$all');
    }
    // No calendar has a year 0.
    expect(dayIn('0000-05-05'), null);
  });

  test('a month is shown in whole weeks from Monday on', () {
    final january = weeksOf('2027-01');
    expect([january.first, january.last, january.length], ['2026-12-28', '2027-01-31', 35]);
    // It begins on a Monday and has 28 days.
    expect(weeksOf('2027-02').length, 28);
    expect(dayWords('2027-01-05'), '5 January 2027');
  });

  test('a click changes one end, and the next click the other one', () {
    final first = clicked((from: null, to: null), '2027-01-12', null);
    expect(first, (from: '2027-01-12', to: null));
    expect(clicked(first, '2027-01-16', '2027-01-12'), (from: '2027-01-12', to: '2027-01-16'));
    // A first day alone waits for the last one, also if it was typed.
    expect(clicked(first, '2027-01-16', null), (from: '2027-01-12', to: '2027-01-16'));
    expect(clicked(first, '2027-01-10', '2027-01-12'), (from: '2027-01-10', to: null));
    const both = (from: '2027-01-12', to: '2027-01-16');
    expect(clicked(both, '2027-01-14', null), (from: '2027-01-14', to: '2027-01-16'));
    expect(clicked((from: '2027-01-13', to: both.to), '2027-01-15', '2027-01-13'), (from: '2027-01-13', to: '2027-01-15'));
    // Only the last one was typed.
    expect(clicked((from: null, to: '2027-01-16'), '2027-01-14', null), (from: '2027-01-14', to: '2027-01-16'));
  });

  test('a range never turns around: the day begins it, and a last one before that goes', () {
    const both = (from: '2027-01-12', to: '2027-01-16');
    expect(clicked(both, '2027-01-20', null), (from: '2027-01-20', to: null));
    expect(clicked((from: null, to: '2027-01-16'), '2027-01-20', null), (from: '2027-01-20', to: null));
    expect(clicked(both, '2027-01-10', '2027-01-12'), (from: '2027-01-10', to: '2027-01-16'));
  });
}
