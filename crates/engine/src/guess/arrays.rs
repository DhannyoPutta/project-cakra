//! What NumPy does, and calculating with whole columns. An array is known by the size of
//! each of its dimensions.

use std::rc::Rc;

use super::Why;
use super::builtin::{FEW, has};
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
    divmod equal exp exp2 expm1 fabs fix flip fliplr flipud float_power floor floor_divide fmax \
    fmin fmod gradient greater greater_equal heaviside hypot invert isclose isfinite isinf isnan \
    less less_equal log log10 log1p log2 logaddexp logical_and logical_not logical_or \
    logical_xor maximum minimum mod multiply nan_to_num nancumsum negative not_equal positive \
    power rad2deg radians real reciprocal remainder rint roll rot90 round sign sin sinc sinh sqrt \
    square subtract tan tanh true_divide trunc unwrap imag bitwise_and bitwise_or bitwise_xor \
    asarray array asanyarray ascontiguousarray zeros_like ones_like empty_like full_like astype \
    triu tril fill ma.masked_invalid byteswap view newbyteorder array_like polyval \
    logistic isnat signbit datetime64 timedelta64 float64 float32 int64 int32 int16 int8 uint8 \
    uint16 uint32 uint64 bool_ intp float16 str_ require conjugate select piecewise";

const ONE: &str = "sum mean std var min max amin amax prod product any all argmax argmin ptp \
    count_nonzero nansum nanmean nanstd nanvar nanmin nanmax nanprod nanargmax nanargmin average \
    median nanmedian percentile quantile nanpercentile nanquantile trapezoid trapz item norm \
    linalg.norm trace";

const SMALL: &str = "errstate seterr geterr set_printoptions printoptions get_printoptions iinfo \
    finfo dtype result_type issubdtype isscalar ndim promote_types can_cast random.seed \
    random.default_rng show_config testing.assert_allclose array_repr array_str \
    get_include random.SeedSequence";

impl Reader<'_> {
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
    fn reduced(&mut self, shape: &[Size], given: &Given, place: usize) -> Value {
        let axis = given.get(place, "axis").cloned();
        let axis = match axis.as_ref().and_then(Value::exact) {
            Some(axis) if axis < 0.0 => shape.len().checked_sub(axis.abs() as usize),
            Some(axis) => Some(axis as usize),
            None => return Value::VALUE,
        };
        let mut shape = shape.to_vec();
        match axis {
            Some(axis) if axis < shape.len() => {
                if given.is_true("keepdims") {
                    shape[axis] = Size::one();
                } else {
                    shape.remove(axis);
                }
                array(shape)
            }
            _ => Value::VALUE,
        }
    }

    pub fn call_numpy(&mut self, name: &str, given: &Given) -> Res<Value> {
        self.work(1_000.0 * NS);
        let first = given
            .all
            .first()
            .cloned()
            .or_else(|| given.named("a").cloned());
        let first = first.unwrap_or(Value::None);
        let first = self.finished(first)?;
        let name = name.strip_prefix("char.").map_or(name, |_| "abs");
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
                let all = self.symbols.times(&size, &size);
                self.charge(Kind::Compute, &all.scaled(NS), None);
                array(vec![size.clone(), size])
            }
            "arange" => {
                let range = self.call_builtin("range", given)?;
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
            "fromiter" | "array" | "asarray" | "asanyarray" | "stack"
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
            "sort" | "argsort" | "msort" => {
                self.sort(&all, 5.0, None);
                array(own)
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
                let more = given
                    .named
                    .iter()
                    .filter(|(name, _)| name.starts_with("return"));
                match more.count() {
                    0 => part,
                    more => Value::Tuple((0..=more).map(|_| part.clone()).collect()),
                }
            }
            "isin" | "in1d" | "intersect1d" | "union1d" | "setdiff1d" | "setxor1d" => {
                let other = given.all.get(1).cloned().unwrap_or(Value::None);
                let other = self.volume(&other);
                self.sort(&all.plus(&other), 8.0, None);
                match name {
                    "isin" | "in1d" => array(own),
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
            "concatenate" | "vstack" | "hstack" | "stack" | "column_stack" | "append" | "r_"
            | "dstack" | "row_stack" | "insert" => self.join_arrays(name, &first, given)?,
            "tile" | "repeat" => {
                let times = self.as_number(&given.all.get(1).cloned().unwrap_or(Value::None));
                let all = self.symbols.times(&all, &times);
                self.charge(Kind::Compute, &all.scaled(2.0 * NS), None);
                array(vec![all])
            }
            "delete" => {
                self.charge(Kind::Compute, &all.scaled(2.0 * NS), None);
                array(own)
            }
            "split" | "array_split" => {
                let count = self.as_number(&given.all.get(1).cloned().unwrap_or(Value::None));
                let mut part = own;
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
            "transpose" | "swapaxes" => {
                let mut own = own;
                own.reverse();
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
                let place = given.number(1, "axis").unwrap_or(0.0).max(0.0) as usize;
                own.insert(place.min(own.len()), Size::one());
                array(own)
            }
            "histogram" | "histogram2d" | "bincount" => {
                self.charge(Kind::Compute, &all.scaled(20.0 * NS), None);
                let part = match name {
                    // As long as the largest number in it.
                    "bincount" => array(vec![self.part_of(&all)]),
                    _ => array(vec![Size::of(FEW)]),
                };
                match name {
                    "bincount" => part,
                    "histogram" => Value::Tuple([part.clone(), part].into()),
                    _ => Value::Tuple([part.clone(), part.clone(), part].into()),
                }
            }
            // They change what they get.
            "fill_diagonal" | "putmask" | "copyto" | "place" => {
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
                let axis = given.number(1, "axis").unwrap_or(0.0).abs() as usize;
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
                self.through(
                    &Given {
                        all: given.all[1..].to_vec(),
                        ..Given::default()
                    },
                    10.0,
                    Kind::Compute,
                );
                Value::None
            }
            "add.reduce" | "maximum.reduce" | "minimum.reduce" | "logical_and.reduce"
            | "logical_or.reduce" | "multiply.reduce" => {
                self.charge(Kind::Compute, &all.scaled(NS), None);
                self.reduced(&own, given, 1)
            }
            "add.accumulate" | "maximum.accumulate" | "minimum.accumulate" => {
                self.charge(Kind::Compute, &all.scaled(NS), None);
                array(own)
            }
            _ if name.starts_with("fft.") => {
                self.sort(&all, 3.0, None);
                array(own)
            }
            _ if name.starts_with("linalg.") && name != "linalg.norm" => {
                self.call_linear(name, &own, given)?
            }
            _ if has(SMALL, name) => match name {
                "random.default_rng" => Value::known("numpy.random"),
                _ => Value::VALUE,
            },
            _ if has(ONE, name) => {
                let is_sort = name.contains("median")
                    || name.contains("quantile")
                    || name.contains("percentile");
                let each = if is_sort { 15.0 } else { 1.0 };
                self.charge(Kind::Compute, &all.scaled(each * NS), None);
                let place = if is_sort && !name.contains("median") {
                    2
                } else {
                    1
                };
                self.reduced(&own, given, place)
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
                        Value::Number(number) => Value::number(number.size),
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
        let axis = given.number(9, "axis");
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
                parts.extend(
                    given
                        .all
                        .iter()
                        .take(3)
                        .map(|one| (Size::one(), one.clone())),
                );
            }
            other => {
                let (count, item, _) = self.all_of(other)?;
                parts.push((count, item));
            }
        }
        let is_side = matches!(name, "column_stack") || name == "hstack" || axis == Some(1.0);
        let is_new = name == "stack";
        let (mut along, mut across) = (Size::default(), Vec::new());
        let mut count_of = Size::default();
        for (count, one) in &parts {
            let shape = self.shape_of(one).unwrap_or_default();
            let shape = match name {
                "vstack" if shape.len() == 1 => vec![Size::one(), shape[0].clone()],
                "column_stack" if shape.len() == 1 => vec![shape[0].clone(), Size::one()],
                _ => shape,
            };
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
        let place = usize::from(is_side && !shape.is_empty());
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
                    self.through(&Given::of(first), 1.0, Kind::Compute);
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
        let mut all = vec![Value::Array(shape.clone())];
        if name
            .split('.')
            .next()
            .is_some_and(|name| name == "flat" || name == "at")
        {
            return self.stop_at_call(name);
        }
        all.extend(given.all.iter().cloned());
        let given = Given {
            all,
            named: given.named.clone(),
            rest: given.rest.clone(),
        };
        if matches!(
            name,
            "save" | "tofile" | "dump" | "tobytes" | "setflags" | "take" | "itemset"
        ) {
            self.through(&Given::of(given.all[0].clone()), 2.0, Kind::Compute);
            return Ok(match (name, given.all.get(1)) {
                ("take", Some(places)) => {
                    let mut own = shape.to_vec();
                    own[0] = self.size(&places.clone()).unwrap_or_else(Size::one);
                    array(own)
                }
                ("tobytes", _) => Value::Text(self.all_in(shape).scaled(8.0), None),
                _ => Value::None,
            });
        }
        if matches!(name, "toarray" | "todense" | "tocsr" | "tocsc" | "tocoo") {
            return self.stop_at_call(name);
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
