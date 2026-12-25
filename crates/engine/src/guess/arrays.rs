//! What NumPy does, and calculating with whole columns. An array is known by the size of
//! each of its dimensions.

use std::rc::Rc;

use super::Why;
use super::builtin::{FEW, has, stepped};
use super::calls::method;
use super::size::{SOME, Size};
use super::tree::{Expr, Is as E, Op};
use super::value::{Given, Is, Picks, Series, Value};
use super::walk::{NS, Reader, Res};
use crate::complexity::Kind;

type Shape = Vec<Size>;

/// They give something for each value.
const EACH: &str = "abs absolute add angle around arccos arccosh arcsin arcsinh arctan arctan2 \
    arctanh cbrt ceil clip conj copy copysign cos cosh cumprod cumsum deg2rad degrees diff divide \
    equal exp exp2 expm1 fabs fix flip fliplr flipud float_power floor floor_divide fmax \
    fmin fmod gradient greater greater_equal heaviside hypot invert isclose isfinite isinf isnan \
    less less_equal log log10 log1p log2 logaddexp logical_and logical_not logical_or \
    logical_xor maximum minimum mod multiply nan_to_num nancumsum negative not_equal positive \
    power rad2deg radians real reciprocal remainder rint roll round sign sin sinc sinh sqrt \
    square subtract tan tanh true_divide trunc unwrap imag bitwise_and bitwise_or bitwise_xor \
    asarray array asanyarray ascontiguousarray zeros_like ones_like empty_like full_like astype \
    triu tril fill view polyval \
    isnat signbit datetime64 timedelta64 float64 float32 int64 int32 int16 int8 uint8 \
    uint16 uint32 uint64 bool_ intp float16 str_ conjugate select ";

const ONE: &str = "sum mean std var min max amin amax prod any all argmax argmin ptp \
    count_nonzero nansum nanmean nanstd nanvar nanmin nanmax nanprod nanargmax nanargmin average \
    median nanmedian percentile quantile nanpercentile nanquantile trapezoid trapz item \
    linalg.norm trace";

const SMALL: &str = "errstate seterr geterr set_printoptions printoptions get_printoptions iinfo \
    finfo dtype result_type issubdtype isscalar ndim promote_types can_cast random.seed \
    random.default_rng show_config testing.assert_allclose array_repr array_str \
    get_include random.SeedSequence";

/// Settings and types, which do no work.
pub(super) fn is_setting(name: &str) -> bool {
    has(SMALL, name)
}

/// A number that goes through these stays about as large as it was.
const SAME: &str = "abs absolute fabs ceil floor rint round around trunc fix positive int64 int32 \
    int16 int8 uint8 uint16 uint32 uint64 intp float64 float32 float16 asarray array asanyarray \
    negative real";

/// The lists above, with the groups of `arguments.txt` that their names are in.
#[cfg(test)]
pub(super) const LISTS: &[(&str, &str)] = &[
    ("numpy array", EACH),
    ("numpy array", ONE),
    ("numpy array python", SAME),
];

impl Reader<'_> {
    /// Puts the values along the last dimension in order, or along another one.
    fn sort_along(&mut self, shape: &[Size], axis: Option<&Value>, each: f64) -> Res<()> {
        let all = self.all_in(shape);
        let along = match axis {
            None => shape.last().cloned(),
            Some(Value::None) => Some(all.clone()),
            Some(axis) => match self.dimension(shape.len(), axis) {
                Some(place) => shape.get(place).cloned(),
                None => return self.stop_at_call("axis"),
            },
        };
        let work = match along {
            Some(along) => self.symbols.times(&all, &along.log_of()),
            None => all,
        };
        self.charge(Kind::Sort, &work.scaled(each * NS), None);
        Ok(())
    }

    /// The place of a dimension, also counted from the end.
    fn dimension(&self, count: usize, axis: &Value) -> Option<usize> {
        let axis = axis.exact()?;
        let place = if axis < 0.0 {
            count as f64 + axis
        } else {
            axis
        };
        (place >= 0.0 && place < count as f64).then_some(place as usize)
    }

    /// What a value is as an array. Nothing for a single one.
    pub fn shape_of(&mut self, value: &Value) -> Option<Shape> {
        self.steps += 1;
        if self.is_over() {
            return None;
        }
        Some(match value {
            Value::Array(shape) => shape.to_vec(),
            Value::Series(one) => vec![one.rows.clone()],
            Value::Frame(one) => vec![one.rows.clone(), one.columns.clone()],
            Value::Cell(cell)
                if matches!(self.cells[*cell].is, Is::List | Is::Tuple | Is::Deque) =>
            {
                let mut shape = vec![self.size_of_cell(*cell)];
                let item = self.cells[*cell].item.clone();
                if !matches!(item, Some(Value::Cell(inner)) if inner == *cell)
                    && let Some(item) = item
                {
                    match &item {
                        // Of rows, or of tuples from the data.
                        Value::Small(_) => {}
                        item => shape.extend(self.shape_of(item).unwrap_or_default()),
                    }
                }
                shape.truncate(6);
                shape
            }
            Value::Tuple(all) => {
                let mut shape = vec![Size::of(all.len() as f64)];
                let mut inner = Vec::new();
                for one in all.iter() {
                    if let Some(own) = self.shape_of(one)
                        && own.len() >= inner.len()
                    {
                        inner = own;
                    }
                }
                shape.extend(inner);
                shape.truncate(6);
                shape
            }
            Value::Items(items) => vec![items.size.clone()?],
            _ => return None,
        })
    }

    fn all_in(&self, shape: &[Size]) -> Size {
        let all = shape.iter();
        all.fold(Size::one(), |all, one| self.symbols.times(&all, one))
    }

    /// Two arrays next to each other, where a dimension of one fits to everything.
    fn broadcast(&self, one: &[Size], other: &[Size]) -> Shape {
        let count = one.len().max(other.len());
        let at = |shape: &[Size], place: usize| {
            let from = count - shape.len();
            place
                .checked_sub(from)
                .and_then(|place| shape.get(place).cloned())
        };
        let one_of = |place| match (at(one, place), at(other, place)) {
            (Some(a), Some(b)) => match (a.number(), b.number()) {
                (Some(1.0), _) => b,
                (_, Some(1.0)) => a,
                _ => self.larger(&a, &b),
            },
            (a, b) => a.or(b).unwrap_or_else(Size::one),
        };
        (0..count).map(one_of).collect()
    }

    /// `a + b`, where at least one of them is a table, a column or an array.
    pub fn elementwise(&mut self, op: Op, one: &Value, other: &Value) -> Res<Value> {
        let one = self.finished(one.clone())?;
        let other = self.finished(other.clone())?;
        if op == Op::Matrix {
            return self.multiply(&one, &other);
        }
        let (a, b) = (self.shape_of(&one), self.shape_of(&other));
        let (a, b) = (a.unwrap_or_default(), b.unwrap_or_default());
        // pandas looks for a column for each value of the other one then.
        if let (Value::Frame(one), Value::Series(many)) | (Value::Series(many), Value::Frame(one)) =
            (&one, &other)
            && one.pandas
            && self.symbols.is_large(&many.rows)
        {
            return self.stop_at_call("this");
        }
        let shape = self.broadcast(&a, &b);
        let all = self.all_in(&shape);
        let is_pandas = |value: &Value| match value {
            Value::Frame(one) => one.pandas,
            Value::Series(one) => one.pandas,
            _ => false,
        };
        let each = if is_pandas(&one) || is_pandas(&other) {
            3.0
        } else {
            1.0
        };
        self.charge(Kind::Compute, &all.scaled(each * NS), None);
        Ok(match (&one, &other) {
            (Value::Frame(_), _) => one,
            (_, Value::Frame(_)) => other,
            (Value::Series(a), Value::Series(b)) => {
                let is_same = match op {
                    Op::And => a.picks == Picks::Same || b.picks == Picks::Same,
                    _ => a.picks == Picks::Same && b.picks == Picks::Same,
                };
                Value::Series(Rc::new(Series {
                    rows: self.larger(&a.rows, &b.rows),
                    picks: if is_same { Picks::Same } else { Picks::Part },
                    ..Series::clone(a)
                }))
            }
            (Value::Series(one), _) | (_, Value::Series(one)) if shape.len() < 2 => {
                Value::Series(Rc::new(Series {
                    rows: shape.first().cloned().unwrap_or_else(Size::one),
                    picks: Picks::Part,
                    ..Series::clone(one)
                }))
            }
            _ => Value::Array(shape.into()),
        })
    }

    /// `a @ b`
    fn multiply(&mut self, one: &Value, other: &Value) -> Res<Value> {
        let (Some(a), Some(b)) = (self.shape_of(one), self.shape_of(other)) else {
            return match self.is_large(one) || self.is_large(other) {
                true => self.stop_at_call("@"),
                false => Ok(Value::VALUE),
            };
        };
        // The last dimension of the first goes along the last but one of the second.
        let column = match b.len() {
            0 | 1 => None,
            count => b.get(count - 1).cloned(),
        };
        let mut work = self.all_in(&a);
        if let Some(column) = &column {
            work = self.symbols.times(&work, column);
        }
        if b.len() > 2 {
            work = self.symbols.times(&work, &self.all_in(&b[..b.len() - 2]));
        }
        self.charge(Kind::Compute, &work.scaled(0.3 * NS), None);
        let mut shape = a[..a.len().saturating_sub(1)].to_vec();
        shape.extend(column);
        Ok(array(shape))
    }

    /// The shape in the first argument of `zeros` and the like.
    fn written_shape(&mut self, value: &Value) -> Res<Shape> {
        Ok(match value {
            Value::Tuple(all) => all.iter().map(|one| self.as_number(one)).collect(),
            Value::Cell(cell) => {
                let fixed = self.cells[*cell].fixed.clone().unwrap_or_default();
                fixed.iter().map(|one| self.as_number(one)).collect()
            }
            Value::None => Vec::new(),
            value => vec![self.as_number(value)],
        })
    }

    /// Without one dimension, or without all of them.
    fn reduced(&mut self, shape: &[Size], given: &Given) -> Res<Value> {
        let keeps = match given.named("keepdims") {
            None | Some(Value::Bool(Some(false))) => false,
            Some(Value::Bool(Some(true))) => true,
            Some(_) => return self.stop_at_call("keepdims"),
        };
        let axes = match given.named("axis") {
            None | Some(Value::None) if keeps => {
                return Ok(array(shape.iter().map(|_| Size::one()).collect()));
            }
            None | Some(Value::None) => return Ok(Value::VALUE),
            Some(Value::Tuple(all)) => all.to_vec(),
            Some(axis) => vec![axis.clone()],
        };
        let mut places = Vec::new();
        for axis in &axes {
            match self.dimension(shape.len(), axis) {
                Some(place) => places.push(place),
                None => return self.stop_at_call("axis"),
            }
        }
        let left = shape.iter().enumerate().filter_map(|(place, one)| {
            match (places.contains(&place), keeps) {
                (true, true) => Some(Size::one()),
                (true, false) => None,
                (false, _) => Some(one.clone()),
            }
        });
        Ok(array(left.collect()))
    }

    pub fn call_numpy(&mut self, name: &str, given: &Given) -> Res<Value> {
        self.work(1_000.0 * NS);
        let first = given.all.first().cloned().unwrap_or(Value::None);
        let first = self.finished(first)?;
        if let Some(name) = name.strip_prefix("random.") {
            return self.call_random(name, given);
        }
        if let Value::Unknown(_) | Value::Object(_) = first
            && self.is_large(&first)
        {
            return self.stop_at_call(name);
        }
        let shape = self.shape_of(&first);
        if let (None, Value::Text(..)) = (&shape, &first)
            && !name.starts_with("load")
            && name != "genfromtxt"
            && name != "fromfile"
        {
            return Ok(Value::VALUE);
        }
        let own = shape.clone().unwrap_or_default();
        let all = self.all_in(&own);
        Ok(match name {
            "zeros" | "ones" | "empty" | "full" => {
                let what = given.get(0, "shape").cloned().unwrap_or(Value::None);
                let shape = self.written_shape(&what)?;
                let all = self.all_in(&shape);
                self.charge(Kind::Compute, &all.scaled(NS), None);
                array(shape)
            }
            "eye" | "identity" => {
                let size = self.as_number(&first);
                let other = given.named("M").filter(|one| !matches!(one, Value::None));
                let other = match other.cloned() {
                    Some(other) => self.as_number(&other),
                    None => size.clone(),
                };
                let all = self.symbols.times(&size, &other);
                self.charge(Kind::Compute, &all.scaled(NS), None);
                array(vec![size, other])
            }
            "arange" => {
                let range = self.call_builtin("range", &stepped(given))?;
                let size = self.size(&range).unwrap_or_else(Size::one);
                self.charge(Kind::Compute, &size.scaled(NS), None);
                array(vec![size])
            }
            "linspace" | "logspace" | "geomspace" => {
                let count = given.get(2, "num").cloned();
                let count = match count {
                    Some(count) => self.as_number(&count),
                    None => Size::of(50.0),
                };
                self.charge(Kind::Compute, &count.scaled(2.0 * NS), None);
                array(vec![count])
            }
            "fromiter" | "array" | "asarray" | "asanyarray"
                if matches!(first, Value::Cell(_) | Value::Items(_) | Value::Tuple(_)) =>
            {
                let each = if matches!(first, Value::Tuple(_)) {
                    2.0
                } else {
                    30.0
                };
                self.charge(Kind::Compute, &all.scaled(each * NS), None);
                array(own)
            }
            "meshgrid" => {
                let mut sizes = Vec::new();
                for value in &given.all {
                    sizes.push(self.size(value).unwrap_or_else(Size::one));
                }
                sizes.reverse();
                let all = self.all_in(&sizes);
                self.charge(
                    Kind::Compute,
                    &all.scaled(given.all.len() as f64 * NS),
                    None,
                );
                Value::Tuple(given.all.iter().map(|_| array(sizes.clone())).collect())
            }
            "where" if given.all.len() == 1 => return self.call_numpy("nonzero", given),
            "nonzero" | "argwhere" | "flatnonzero" => {
                self.charge(Kind::Compute, &all.scaled(3.0 * NS), None);
                let picks = match &first {
                    Value::Series(one) => one.picks,
                    _ => Picks::Part,
                };
                let part = match picks {
                    Picks::Part => all.scaled(SOME),
                    Picks::Same => self.part_of(&all),
                };
                match name {
                    "nonzero" => {
                        Value::Tuple(own.iter().map(|_| array(vec![part.clone()])).collect())
                    }
                    "argwhere" => array(vec![part, Size::of(own.len() as f64)]),
                    _ => array(vec![part]),
                }
            }
            "sort" | "argsort" => {
                self.sort_along(&own, given.named("axis"), 5.0)?;
                match given.named("axis") {
                    Some(Value::None) => array(vec![all]),
                    _ => array(own),
                }
            }
            "lexsort" => {
                self.sort(&all, 10.0, None);
                array(own.get(1..).unwrap_or_default().to_vec())
            }
            "partition" | "argpartition" => {
                self.charge(Kind::Compute, &all.scaled(15.0 * NS), None);
                array(own)
            }
            "unique" => {
                self.sort(&all, 5.0, None);
                let part = array(vec![self.part_of(&all)]);
                let more = ["return_index", "return_inverse", "return_counts"];
                match more.iter().filter(|name| given.is_true(name)).count() {
                    0 => part,
                    more => Value::Tuple((0..=more).map(|_| part.clone()).collect()),
                }
            }
            "isin" | "intersect1d" | "union1d" | "setdiff1d" | "setxor1d" => {
                let other = given.all.get(1).cloned().unwrap_or(Value::None);
                let other = self.volume(&other);
                self.sort(&all.plus(&other), 8.0, None);
                match name {
                    "isin" => array(own),
                    "union1d" => array(vec![all.plus(&other)]),
                    _ => array(vec![all.scaled(SOME)]),
                }
            }
            "searchsorted" | "digitize" | "interp" => {
                let (of, inside) = match name {
                    "searchsorted" => (given.all.get(1).cloned().unwrap_or(Value::None), first),
                    _ => (first, given.all.get(1).cloned().unwrap_or(Value::None)),
                };
                let shape = self.shape_of(&of).unwrap_or_default();
                let size = self.size(&inside).unwrap_or_else(Size::one);
                let work = self.symbols.times(&self.all_in(&shape), &size.log_of());
                self.charge(Kind::Compute, &work.scaled(3.0 * NS), None);
                array(shape)
            }
            "where" | "select" | "piecewise" => {
                let mut shape = own;
                for value in &given.all[1..] {
                    if let Some(other) = self.shape_of(value) {
                        shape = self.broadcast(&shape, &other);
                    }
                }
                let all = self.all_in(&shape);
                self.charge(Kind::Compute, &all.scaled(3.0 * NS), None);
                array(shape)
            }
            "inner" | "vdot" if own.len() > 1 => return self.stop_at_call(name),
            "dot" | "matmul" | "inner" | "vdot" => {
                let other = given.all.get(1).cloned().unwrap_or(Value::None);
                match other {
                    Value::Number(_) | Value::Small(_) => {
                        self.elementwise(Op::Multiply, &array(own), &other)?
                    }
                    other => self.multiply(&first, &other)?,
                }
            }
            "outer" | "subtract.outer" | "add.outer" | "multiply.outer" | "equal.outer"
            | "less.outer" | "greater.outer" => {
                let other = given.all.get(1).cloned().unwrap_or(Value::None);
                let other = self.volume(&other);
                let work = self.symbols.times(&all, &other);
                self.charge(Kind::Compute, &work.scaled(1.5 * NS), None);
                array(vec![all, other])
            }
            "concatenate" | "vstack" | "hstack" | "stack" | "column_stack" | "append"
            | "row_stack" | "insert" => self.join_arrays(name, &first, given)?,
            "tile" => {
                let times = given.named("reps").cloned().unwrap_or(Value::None);
                let mut times = self.written_shape(&times)?;
                let mut own = own;
                while own.len() < times.len() {
                    own.insert(0, Size::one());
                }
                while times.len() < own.len() {
                    times.insert(0, Size::one());
                }
                let shape = own.iter().zip(&times);
                let shape: Shape = shape
                    .map(|(one, times)| self.symbols.times(one, times))
                    .collect();
                let all = self.all_in(&shape);
                self.charge(Kind::Compute, &all.scaled(2.0 * NS), None);
                array(shape)
            }
            "repeat" => {
                let times = given.named("repeats").cloned().unwrap_or(Value::None);
                if !matches!(times, Value::Number(_)) {
                    return self.stop(Why::Number);
                }
                let times = self.as_number(&times);
                let mut own = own;
                let place = match given.named("axis") {
                    None | Some(Value::None) => {
                        own = vec![all];
                        Some(0)
                    }
                    Some(axis) => self.dimension(own.len(), axis),
                };
                let Some(place) = place else {
                    return self.stop_at_call("axis");
                };
                own[place] = self.symbols.times(&own[place], &times);
                let all = self.all_in(&own);
                self.charge(Kind::Compute, &all.scaled(2.0 * NS), None);
                array(own)
            }
            "delete" => {
                self.charge(Kind::Compute, &all.scaled(2.0 * NS), None);
                array(own)
            }
            "split" | "array_split" => {
                let count = self.as_number(&given.all.get(1).cloned().unwrap_or(Value::None));
                let mut part = own;
                if part.is_empty() {
                    return self.stop_at_call(name);
                }
                let Some(size) = part.first().and_then(|first| first.over(&count)) else {
                    return self.stop(Why::Number);
                };
                part[0] = size;
                self.list(count, array(part), None)
            }
            "reshape" => {
                let dimensions = match given.all.get(1) {
                    Some(Value::Tuple(all)) => all.to_vec(),
                    _ => given.all[1..].to_vec(),
                };
                self.reshaped(&all, &dimensions)?
            }
            "ravel" | "flatten" | "flat" => {
                self.charge(Kind::Compute, &all.scaled(0.5 * NS), None);
                array(vec![all])
            }
            "transpose" => {
                let axes = match &given.all[1..] {
                    [] | [Value::None] => (0..own.len())
                        .rev()
                        .map(|place| Value::exactly(place as f64))
                        .collect(),
                    [Value::Tuple(axes)] => axes.to_vec(),
                    axes => axes.to_vec(),
                };
                let mut shape = Vec::new();
                for axis in &axes {
                    match self.dimension(own.len(), axis) {
                        Some(place) => shape.push(own[place].clone()),
                        None => return self.stop_at_call("axis"),
                    }
                }
                array(shape)
            }
            "swapaxes" => {
                let place = |name| self.dimension(own.len(), given.named(name)?);
                let (Some(one), Some(other)) = (place("axis1"), place("axis2")) else {
                    return self.stop_at_call("axis");
                };
                let mut own = own;
                own.swap(one, other);
                array(own)
            }
            "squeeze" => array(
                own.into_iter()
                    .filter(|one| one.number() != Some(1.0))
                    .collect(),
            ),
            "atleast_1d" | "atleast_2d" => array(own),
            "expand_dims" => {
                let mut own = own;
                let axis = given.named("axis").cloned().unwrap_or(Value::None);
                let Some(place) = self.dimension(own.len() + 1, &axis) else {
                    return self.stop_at_call("axis");
                };
                own.insert(place, Size::one());
                array(own)
            }
            "histogram" | "histogram2d" | "bincount" => {
                self.charge(Kind::Compute, &all.scaled(20.0 * NS), None);
                let part = match name {
                    // As long as the largest number in it.
                    "bincount" => array(vec![self.any(Why::Number)]),
                    _ => match given.named("bins").cloned() {
                        None => array(vec![Size::of(FEW)]),
                        Some(Value::Number(bins)) => array(vec![bins.size]),
                        // As many as fit to the data.
                        Some(Value::Text(..)) => array(vec![self.part_of(&all)]),
                        Some(bins) => match self.shape_of(&bins) {
                            Some(shape) if shape.len() == 1 && name == "histogram" => {
                                let log = shape[0].log_of();
                                let work = self.symbols.times(&all, &log);
                                self.charge(Kind::Compute, &work.scaled(3.0 * NS), None);
                                array(shape)
                            }
                            _ => array(vec![Size::of(FEW)]),
                        },
                    },
                };
                match name {
                    "bincount" => part,
                    "histogram" => Value::Tuple([part.clone(), part].into()),
                    _ => Value::Tuple([part.clone(), part.clone(), part].into()),
                }
            }
            // They change what they get.
            "fill_diagonal" | "putmask" | "copyto" => {
                self.charge(Kind::Compute, &all.scaled(NS), None);
                Value::None
            }
            "polyfit" | "polynomial.polyfit" => {
                self.charge(Kind::Compute, &all.scaled(50.0 * NS), None);
                array(vec![Size::of(3.0)])
            }
            "poly1d" | "polynomial.Polynomial" => Value::known("numpy.exp"),
            "convolve" | "correlate" => {
                let other = given.all.get(1).cloned().unwrap_or(Value::None);
                let other = self.volume(&other);
                let work = self.symbols.times(&all, &other);
                self.charge(Kind::Compute, &work.scaled(NS), None);
                array(vec![all])
            }
            "corrcoef" | "cov" => {
                // One row is one variable, if nobody says otherwise.
                let (mut variables, mut count) = match &own[..] {
                    [one] => (Size::of(2.0), one.clone()),
                    [one, other, ..] => (one.clone(), other.clone()),
                    [] => (Size::one(), Size::one()),
                };
                let by_column = given.get(2, "rowvar").cloned();
                if matches!(by_column, Some(Value::Bool(Some(false)))) {
                    std::mem::swap(&mut variables, &mut count);
                }
                let pairs = self.symbols.times(&variables, &variables);
                let work = self.symbols.times(&pairs, &count);
                self.charge(Kind::Compute, &work.scaled(NS), None);
                array(vec![variables.clone(), variables])
            }
            "apply_along_axis" => {
                let of = given.all.get(2).cloned().unwrap_or(Value::None);
                let shape = self.shape_of(&of).unwrap_or_default();
                let axis = given.named("axis");
                let axis = axis.and_then(|axis| self.dimension(shape.len(), axis));
                let axis = axis.unwrap_or(9);
                let (Some(along), 2) = (shape.get(axis).cloned(), shape.len()) else {
                    return self.stop_at_call(name);
                };
                let turns = shape[1 - axis.min(1)].clone();
                self.charge(Kind::Loops, &turns.scaled(5_000.0 * NS), None);
                self.each_call(&turns, None, &first, &Given::of(array(vec![along])))?;
                array(vec![turns])
            }
            "vectorize" => super::calls::made("numpy.vectorize", vec![first], Size::one()),
            "nditer" | "ndenumerate" => {
                Value::items(all, Value::Tuple([Value::VALUE, Value::VALUE].into()), None)
            }
            "ndindex" => {
                let shape = self.written_shape(&Value::Tuple(given.all.clone().into()))?;
                let all = self.all_in(&shape);
                Value::items(all, Value::VALUE, None)
            }
            "triu_indices" | "tril_indices" => {
                let size = self.as_number(&first);
                let all = self.symbols.times(&size, &size).scaled(0.5);
                self.charge(Kind::Compute, &all.scaled(3.0 * NS), None);
                Value::Tuple([array(vec![all.clone()]), array(vec![all])].into())
            }
            "allclose" | "array_equal" | "array_equiv" => {
                self.charge(Kind::Compute, &all.scaled(3.0 * NS), None);
                Value::Bool(None)
            }
            "loadtxt" | "genfromtxt" | "load" | "fromfile" => {
                let Some(content) = self.content_of(&first) else {
                    return self.stop(Why::Holds("this file".to_owned()));
                };
                let shape = vec![content.lines.clone(), content.columns.clone()];
                let all = self.all_in(&shape);
                self.charge(Kind::Through, &all.scaled(100.0 * NS), content.name.clone());
                array(shape)
            }
            "save" | "savetxt" | "savez" | "savez_compressed" => {
                self.through(given, 30.0, Kind::Save);
                Value::None
            }
            "tolist" => {
                self.charge(Kind::Loops, &all.scaled(15.0 * NS), None);
                let mut item = Value::VALUE;
                for size in own.iter().rev() {
                    item = self.list(size.clone(), item, None);
                }
                item
            }
            // `np.add.at(counts, places, 1)`
            _ if name.ends_with(".at") => {
                self.through(&given.skip(1), 10.0, Kind::Compute);
                Value::None
            }
            "add.reduce" | "maximum.reduce" | "minimum.reduce" | "logical_and.reduce"
            | "logical_or.reduce" | "multiply.reduce" => {
                self.charge(Kind::Compute, &all.scaled(NS), None);
                // It goes along the first dimension if nobody says otherwise.
                match given.named("axis") {
                    None => array(own.get(1..).unwrap_or_default().to_vec()),
                    Some(_) => self.reduced(&own, given)?,
                }
            }
            "add.accumulate" | "maximum.accumulate" | "minimum.accumulate" => {
                self.charge(Kind::Compute, &all.scaled(NS), None);
                array(own)
            }
            "fft.fftfreq" | "fft.rfftfreq" => {
                let count = self.as_number(&first);
                self.charge(Kind::Compute, &count.scaled(2.0 * NS), None);
                array(vec![count])
            }
            "fft.fftshift" | "fft.ifftshift" => {
                self.charge(Kind::Compute, &all.scaled(2.0 * NS), None);
                array(own)
            }
            _ if name.starts_with("fft.") => {
                self.sort_along(&own, None, 3.0)?;
                array(own)
            }
            _ if name.starts_with("linalg.") && name != "linalg.norm" => {
                self.call_linear(name, &own, given)?
            }
            // The largest one stretches a vector the most, which takes more than one look.
            "linalg.norm"
                if own.len() > 1
                    && given.named("axis").is_none()
                    && given.named("ord").is_some_and(|ord| {
                        !matches!(ord, Value::None) && ord.literal() != Some("fro")
                    }) =>
            {
                return self.stop_at_call(name);
            }
            _ if has(ONE, name) => {
                let is_sort = name.contains("median")
                    || name.contains("quantile")
                    || name.contains("percentile");
                let each = if is_sort { 15.0 } else { 1.0 };
                self.charge(Kind::Compute, &all.scaled(each * NS), None);
                self.reduced(&own, given)?
            }
            "maximum" | "minimum"
                if own.is_empty() && matches!(given.all.get(1), Some(Value::Number(_))) =>
            {
                let pair = Given {
                    all: given.all.iter().take(2).cloned().collect(),
                    ..Given::default()
                };
                self.call_builtin(&name[..3], &pair)?
            }
            _ if has(EACH, name) => {
                let mut shape = shape;
                for value in given.all.iter().skip(1) {
                    if let Some(other) = self.shape_of(value) {
                        shape = Some(self.broadcast(&shape.unwrap_or_default(), &other));
                    }
                }
                let Some(shape) = shape else {
                    // Of a single value.
                    return Ok(match first {
                        Value::Number(_) if has(SAME, name) => {
                            self.call_builtin("float", &Given::of(first))?
                        }
                        Value::Number(number) if name.starts_with("log") => {
                            let size = self.symbols.amount(&number.size);
                            Value::number(size.log_of())
                        }
                        Value::Number(_) => Value::number(self.any(Why::Number)),
                        Value::Expr(_) => first,
                        _ => Value::VALUE,
                    });
                };
                let all = self.all_in(&shape);
                let is_free = matches!(name, "asarray" | "real" | "view");
                let each = if is_free { 0.1 } else { 3.0 };
                self.charge(Kind::Compute, &all.scaled(each * NS), None);
                match first {
                    // pandas gives back what it is given.
                    Value::Series(_) | Value::Frame(_) if !name.contains("array") => first,
                    _ => array(shape),
                }
            }
            _ => {
                let path = format!("numpy.{name}");
                return self.call_unknown(&Value::known(&path), &path, given);
            }
        })
    }

    fn reshaped(&mut self, all: &Size, dimensions: &[Value]) -> Res<Value> {
        let mut shape = Vec::new();
        let mut rest = all.clone();
        let mut open = None;
        for (place, one) in dimensions.iter().enumerate() {
            if one.exact() == Some(-1.0) {
                open = Some(place);
                shape.push(Size::one());
                continue;
            }
            let size = self.as_number(one);
            match rest.over(&size) {
                Some(left) => rest = left,
                None => return self.stop(Why::Number),
            }
            shape.push(size);
        }
        if let Some(open) = open {
            shape[open] = rest;
        }
        Ok(array(shape))
    }

    fn join_arrays(&mut self, name: &str, first: &Value, given: &Given) -> Res<Value> {
        let axis = match given.named("axis") {
            None | Some(Value::None) => None,
            Some(axis) => match axis.exact() {
                Some(axis) => Some(axis),
                None => return self.stop_at_call("axis"),
            },
        };
        if axis.is_some_and(|axis| !matches!(axis, 0.0 | 1.0 | -1.0)) {
            return self.stop_at_call("axis");
        }
        let is_last = axis.is_some_and(|axis| axis.abs() == 1.0);
        let mut parts: Vec<(Size, Value)> = Vec::new();
        match first {
            Value::Tuple(all) if name != "append" => {
                parts.extend(all.iter().map(|one| (Size::one(), one.clone())));
            }
            Value::Cell(cell) if name != "append" && self.cells[*cell].fixed.is_some() => {
                let fixed = self.cells[*cell].fixed.clone().unwrap_or_default();
                parts.extend(fixed.into_iter().map(|one| (Size::one(), one)));
            }
            _ if name == "append" || name == "insert" => {
                let more = given.named("values").cloned().unwrap_or(Value::None);
                parts.extend([first.clone(), more].map(|one| (Size::one(), one)));
                // Without an axis, all of it becomes one long list.
                if axis.is_none() {
                    for (_, one) in &mut parts {
                        let size = self.volume(one);
                        *one = array(vec![size]);
                    }
                }
            }
            other => {
                let (count, item, _) = self.all_of(other)?;
                parts.push((count, item));
            }
        }
        let is_new = name == "stack";
        let is_side = matches!(name, "column_stack" | "hstack") || is_last && !is_new;
        let (mut along, mut across) = (Size::default(), Vec::new());
        let mut count_of = Size::default();
        for (count, one) in &parts {
            let shape = self.shape_of(one).unwrap_or_default();
            let shape = match name {
                "vstack" | "row_stack" if shape.len() == 1 => vec![Size::one(), shape[0].clone()],
                "column_stack" if shape.len() == 1 => vec![shape[0].clone(), Size::one()],
                _ => shape,
            };
            // `axis=-1` of something with three dimensions.
            if is_last && shape.len() > 2 {
                return self.stop_at_call("axis");
            }
            let is_side = is_side && shape.len() > 1;
            let place = usize::from(is_side);
            let own = shape.get(place).cloned().unwrap_or_else(Size::one);
            along = along.plus(&self.symbols.times(count, &own));
            count_of = count_of.plus(count);
            let mut rest = shape;
            if is_new {
                along = count_of.clone();
            } else if place < rest.len() {
                rest.remove(place);
            }
            if rest.len() >= across.len() {
                across = rest;
            }
        }
        along = self.symbols.amount(&along);
        let mut shape = across;
        let place = usize::from((is_side || is_new && is_last) && !shape.is_empty());
        shape.insert(place.min(shape.len()), along);
        let all = self.all_in(&shape);
        self.charge(Kind::Compute, &all.scaled(1.5 * NS), None);
        self.charge(Kind::Compute, &count_of.scaled(200.0 * NS), None);
        Ok(array(shape))
    }

    fn call_linear(&mut self, name: &str, shape: &[Size], given: &Given) -> Res<Value> {
        let (a, b) = match shape {
            [a, b] => (a.clone(), b.clone()),
            [] => return Ok(Value::VALUE),
            _ => return self.stop_at_call(name),
        };
        let (small, large) = (self.smaller(&a, &b), self.larger(&a, &b));
        let all = self.symbols.times(&a, &b);
        let is_full = name == "linalg.svd"
            && !matches!(given.named("full_matrices"), Some(Value::Bool(Some(false))));
        let work = self
            .symbols
            .times(&all, if is_full { &large } else { &small });
        self.charge(Kind::Compute, &work.scaled(2.0 * NS), None);
        let other = given.all.get(1).cloned();
        if let ("linalg.solve" | "linalg.lstsq", Some(other)) = (name, &other) {
            // Each column of the other side is worked out by itself.
            let size = self.volume(other);
            let work = self.symbols.times(&size, &small);
            self.charge(Kind::Compute, &work.scaled(2.0 * NS), None);
        }
        Ok(match name {
            "linalg.inv" | "linalg.cholesky" | "linalg.matrix_power" => array(vec![a, b]),
            "linalg.pinv" => array(vec![b, a]),
            "linalg.solve" => other.unwrap_or(Value::VALUE),
            "linalg.lstsq" => {
                Value::Tuple([array(vec![b]), Value::VALUE, Value::VALUE, Value::VALUE].into())
            }
            "linalg.eig" | "linalg.eigh" => {
                Value::Tuple([array(vec![a.clone()]), array(vec![a, b])].into())
            }
            "linalg.eigvals" | "linalg.eigvalsh" => array(vec![a]),
            "linalg.qr" => {
                Value::Tuple([array(vec![a, small.clone()]), array(vec![small, b])].into())
            }
            "linalg.svd" => {
                let left = if is_full { a.clone() } else { small.clone() };
                let right = if is_full { b.clone() } else { small.clone() };
                Value::Tuple(
                    [
                        array(vec![a, left]),
                        array(vec![small]),
                        array(vec![right, b]),
                    ]
                    .into(),
                )
            }
            "linalg.det" | "linalg.slogdet" | "linalg.matrix_rank" | "linalg.cond" => Value::VALUE,
            _ => return self.stop_at_call(name),
        })
    }

    fn call_random(&mut self, name: &str, given: &Given) -> Res<Value> {
        let first = given.all.first().cloned().unwrap_or(Value::None);
        let shape = match name {
            "default_rng" | "RandomState" | "Generator" => return Ok(Value::known("numpy.random")),
            "seed" => return Ok(Value::None),
            "rand" | "randn" => {
                let all = Value::Tuple(given.all.clone().into());
                self.written_shape(&all)?
            }
            "random" | "random_sample" | "standard_normal" | "standard_exponential" => {
                let size = given.get(0, "size").cloned().unwrap_or(Value::None);
                self.written_shape(&size)?
            }
            "permutation" | "permuted" | "shuffle" => {
                let shape = match &first {
                    Value::Number(number) => vec![number.size.clone()],
                    first => self.shape_of(first).unwrap_or_default(),
                };
                let all = self.all_in(&shape);
                self.charge(Kind::Compute, &all.scaled(15.0 * NS), None);
                return Ok(match name {
                    "shuffle" => Value::None,
                    _ => array(shape),
                });
            }
            "choice" | "integers" | "randint" | "normal" | "uniform" | "exponential"
            | "poisson" | "binomial" | "gamma" | "beta" | "lognormal" | "laplace" | "geometric"
            | "gumbel" | "chisquare" | "triangular" | "logistic" | "pareto" | "weibull"
            | "zipf" => {
                let place = match name {
                    "choice" | "exponential" | "poisson" | "geometric" | "chisquare" | "pareto"
                    | "weibull" | "zipf" => 1,
                    "triangular" => 3,
                    _ => 2,
                };
                if name == "choice" {
                    let all = match &first {
                        // All of them are put in another order first.
                        Value::Number(number) if given.named("replace").is_some() => {
                            self.symbols.amount(&number.size)
                        }
                        first => self.volume(first),
                    };
                    self.charge(Kind::Compute, &all.scaled(10.0 * NS), None);
                }
                let size = given.get(place, "size").cloned().unwrap_or(Value::None);
                self.written_shape(&size)?
            }
            _ => return self.unless_plain(name, given),
        };
        if shape.is_empty() {
            return Ok(Value::VALUE);
        }
        let all = self.all_in(&shape);
        self.charge(Kind::Compute, &all.scaled(10.0 * NS), None);
        Ok(array(shape))
    }

    fn unless_plain(&mut self, name: &str, given: &Given) -> Res<Value> {
        self.call_unknown(&Value::VALUE, name, given)
    }

    pub fn call_on_array(&mut self, shape: &Rc<[Size]>, name: &str, given: &Given) -> Res<Value> {
        let given = given.after(Value::Array(shape.clone()));
        if matches!(
            name,
            "save" | "tofile" | "dump" | "tobytes" | "setflags" | "take"
        ) {
            self.through(&Given::of(given.all[0].clone()), 2.0, Kind::Compute);
            return Ok(match (name, given.named("indices")) {
                ("take", Some(places)) => {
                    let mut own = shape.to_vec();
                    own[0] = self.size(&places.clone()).unwrap_or_else(Size::one);
                    array(own)
                }
                ("tobytes", _) => Value::Text(self.all_in(shape).scaled(8.0), None),
                _ => Value::None,
            });
        }
        self.call_numpy(name, &given)
    }

    pub fn array_member(&mut self, shape: &Rc<[Size]>, name: &str) -> Value {
        match name {
            "shape" => Value::Tuple(shape.iter().map(|one| Value::number(one.clone())).collect()),
            "size" => Value::number(self.all_in(shape)),
            "ndim" => Value::exactly(shape.len() as f64),
            "T" => array(shape.iter().rev().cloned().collect()),
            "flat" => Value::items(self.all_in(shape), Value::VALUE, None),
            "real" | "imag" => Value::Array(shape.clone()),
            "dtype" | "nbytes" | "itemsize" | "flags" | "strides" => Value::VALUE,
            _ => method(&Value::Array(shape.clone()), name),
        }
    }

    /// `x[i]`, `x[:, 0]`, `x[mask]` and `x[:, None]`
    pub fn array_item(&mut self, shape: &Rc<[Size]>, at: &Expr, key: &Value) -> Res<Value> {
        let one = std::slice::from_ref(key);
        let (keys, written) = match (key, &at.is) {
            (Value::Tuple(keys), E::Tuple(written)) => (&keys[..], &written[..]),
            _ => (one, std::slice::from_ref(at)),
        };
        let mut left = shape.iter();
        let mut new = Vec::new();
        let mut lists = 0;
        for (key, written) in keys.iter().zip(written) {
            let is_new = matches!(written.is, E::None)
                || matches!(key, Value::Known(path) if &**path == "numpy.newaxis");
            if is_new {
                new.push(Size::one());
                continue;
            }
            if let Value::Bool(_) = key {
                return self.stop_at_call("this");
            }
            let Some(size) = left.next() else {
                break;
            };
            match key {
                // A slice. How long it is does not matter, as long as it is not longer.
                Value::None => new.push(size.clone()),
                Value::Slice(parts) => new.push(self.length(size, parts)),
                Value::Number(_) | Value::Small(_) | Value::Unset => {}
                Value::Known(_) => new.push(size.clone()),
                Value::Unknown(_) if self.is_large(key) => return self.stop_at_call("this"),
                Value::Unknown(_) => {}
                key => {
                    // Several lists of places go along each other.
                    lists += 1;
                    let own = self.shape_of(key).unwrap_or_default();
                    // A mask can go over all dimensions at once.
                    let mut whole = size.clone();
                    for _ in 1..own.len().min(shape.len()) {
                        if own.len() > 1
                            && own.get(1) == shape.get(1)
                            && let Some(more) = left.next()
                        {
                            whole = self.symbols.times(&whole, more);
                        }
                    }
                    if lists > 1 {
                        continue;
                    }
                    let count = self.all_in(&own);
                    let picks = match key {
                        Value::Series(one) => one.picks,
                        _ => Picks::Part,
                    };
                    new.push(match (count == whole, picks) {
                        (_, Picks::Same) => self.part_of(&whole),
                        (true, Picks::Part) if own.len() == 1 && !is_places(key) => {
                            whole.scaled(SOME)
                        }
                        _ => count,
                    });
                }
            }
        }
        new.extend(left.cloned());
        if lists > 0 {
            let all = self.all_in(&new);
            self.charge(Kind::Compute, &all.scaled(3.0 * NS), None);
        }
        Ok(array(new))
    }
}

/// Whether it can be a list of places and not a mask. Both are as large as what they
/// belong to at most, so this only matters for the weight.
const fn is_places(key: &Value) -> bool {
    matches!(key, Value::Cell(_))
}

pub(super) fn array(shape: Shape) -> Value {
    match shape.is_empty() {
        true => Value::VALUE,
        false => Value::Array(shape.into()),
    }
}
