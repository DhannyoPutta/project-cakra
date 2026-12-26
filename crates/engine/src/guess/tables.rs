//! What Polars, pandas and PyArrow do with tables and columns.
//!
//! The lists hold the names of methods that behave alike. A method that is in none of
//! them is unknown.

use std::rc::Rc;

use super::Why;
use super::builtin::{FEW, has, series, stepped};
use super::calls::method;
use super::size::{Is as SymbolIs, SOME, Size, Symbol};
use super::tree::Expr;
use super::value::{
    Cell, Charge, Expression, Frame, Given, Grouped, Holds, Is, Keys, Name, Picks, Series, Value,
};
use super::walk::{NS, Reader, Res, both};
use crate::complexity::Kind;

/// They make one row out of each, or one value.
const EACH_ROW: &str = "with_columns with_columns_seq select select_seq drop rename cast fill_null \
    fillna fill_nan assign astype reset_index set_index copy clone lazy to_pandas \
    replace replace_strict round abs clip shift diff cumsum cumprod cummax cummin cum_sum \
    cum_prod cum_max cum_min cum_count ffill bfill forward_fill backward_fill interpolate isna \
    notna isnull notnull is_null is_not_null is_nan is_not_nan is_finite is_infinite isin is_in \
    where mask to_frame select_dtypes infer_objects convert_dtypes add sub mul div truediv \
    floordiv mod pow radd rsub rmul rdiv with_row_index with_row_count hstack insert rechunk \
    shrink_to_fit shrink_dtype set_axis add_prefix add_suffix pct_change between is_between \
    is_duplicated is_unique duplicated is_first_distinct is_last_distinct alias eq ne lt le gt \
    ge neg not_ and_ or_ xor sqrt cbrt exp log log10 log1p sin cos tan arcsin arccos arctan \
    sinh cosh tanh sign floor ceil degrees radians hash reverse \
    to_physical set_sorted truncate tz_localize tz_convert to_period \
    to_timestamp cut factorize rle_id ewm_mean ewm_std ewm_var peak_max \
    peak_min to_datetime to_numeric to_timedelta drop_columns rename_columns \
    append_column combine_chunks add_column set_column cache droplevel swaplevel \
    rename_axis eval \
    is_not_nan gather_every repeat_by \
    ";

/// The same, but giving fewer rows.
const FEWER: &str = "dropna drop_nulls drop_nans remove";

const DIFFERENT: &str = "unique drop_duplicates";

const FIRST: &str = "head tail limit sample nlargest nsmallest top_k bottom_k slice \
    fetch";

/// They give one value for a column.
const ONE: &str = "sum mean min max median std var count nunique n_unique null_count quantile any \
    all first last idxmax idxmin prod product skew kurt kurtosis sem arg_max arg_min argmax \
    argmin len item approx_n_unique nan_max nan_min dot corr cov autocorr entropy \
    is_empty bitwise_and bitwise_or bitwise_xor has_nulls product describe implode \
    max_by min_by";

const SORTS: &str = "sort sort_values sort_index sort_by rank argsort arg_sort mode \
    qcut rolling_median rolling_quantile";

const WRITES: &str = "write_csv to_csv write_parquet to_parquet write_json to_json write_ndjson \
    write_excel to_excel to_string to_html to_markdown to_latex write_ipc write_ipc_stream \
    to_feather to_pickle write_avro glimpse write_clipboard \
    sink_csv sink_parquet sink_ipc sink_ndjson ";

/// What they are about has nothing to do with the rows.
const ABOUT: &str = "info memory_usage estimated_size explain collect_schema equals \
    get_column_index n_chunks show_graph \
    ";

/// Behind these, a column has functions of one kind.
const PARTS: &str = "str dt cat list struct arr bin name array ext";

/// These still work as before when the values of a column are long lists.
const WITH_LISTS: &str = "explode select with_columns filter sort sort_values head tail limit drop \
    rename reset_index lazy copy clone write_parquet write_json write_ndjson to_parquet to_json \
    to_pickle to_csv sink_parquet collect_schema";

/// They change how a package shows things, or stand for a value.
const SETTINGS: &str = "set_option option_context reset_option get_option enable_string_cache \
    set_random_seed build_info show_versions thread_pool_size disable_string_cache";

const TYPES: &str = "Config Timestamp Timedelta Grouper Period DateOffset Interval StringCache \
    Int8 Int16 Int32 Int64 Int128 UInt8 UInt16 UInt32 UInt64 Float32 Float64 Boolean String Utf8 \
    Date Datetime Duration Time Categorical Enum List Array Struct Field Object Binary Null \
    Decimal Unknown Schema CategoricalDtype DatetimeTZDtype StringDtype Int64Dtype Int32Dtype \
    Float64Dtype BooleanDtype NA NaT";

const ARROW: &str = "schema field int8 int16 int32 int64 uint8 uint16 uint32 uint64 float32 float64 \
    string utf8 large_string bool_ date32 date64 timestamp list_ struct dictionary binary decimal128 \
    time32 time64 duration null map_ large_list";

const WINDOWS: &str = "rolling expanding ewm";

/// The functions of Polars that are about columns.
const COLUMNS: &str = "col lit all exclude nth element concat_str concat_list format struct when \
    coalesce max_horizontal min_horizontal sum_horizontal mean_horizontal any_horizontal \
    all_horizontal cum_sum_horizontal date datetime duration time from_epoch arctan2 field \
    int_range arange date_range datetime_range cum_count \
    cum_sum corr cov map_batches map_groups \
    ones zeros repeat first last len count sum \
    mean min max median std var n_unique implode quantile approx_n_unique head tail";

/// Readers of files, and the nanoseconds that each value takes.
const READERS: [(&str, f64); 3] = [
    (
        "read_csv scan_csv read_csv_batched read_json read_ndjson scan_ndjson read_table \
         read_fwf read_xml read_html",
        15.0,
    ),
    (
        "read_parquet scan_parquet read_ipc scan_ipc read_feather read_ipc_stream read_orc \
         read_pickle parquet.read_table parquet.ParquetFile feather.read_table",
        1.5,
    ),
    ("read_excel read_ods read_avro", 2_000.0),
];

pub(super) fn frame(rows: Size, columns: Size, name: Name) -> Frame {
    Frame {
        rows,
        columns,
        pandas: false,
        name,
        is_grouped: false,
        keys: None,
        holds: Holds::Values,
        lists: Rc::default(),
        is_loose: false,
        grows_at: None,
        waits: None,
    }
}

pub(super) fn column(frame: &Frame) -> Value {
    Value::Series(Rc::new(Series {
        rows: frame.rows.clone(),
        pandas: frame.pandas,
        name: frame.name.clone(),
        keys: frame.keys.clone(),
        holds: frame.holds,
        picks: Picks::Part,
    }))
}

fn table(frame: Frame) -> Value {
    Value::Frame(Rc::new(frame))
}

/// What a table is after a column got something new, if that matters for later.
pub(super) fn with_column(of: &Frame, name: Option<&str>, holds: Holds) -> Option<Value> {
    let is_in = |all: &[Rc<str>]| name.is_none_or(|name| all.iter().any(|one| &**one == name));
    let mut new = of.clone();
    if of.keys.as_ref().is_some_and(|keys| is_in(keys)) {
        new.keys = None;
    }
    new.holds = new.holds.max(match holds {
        Holds::Groups => Holds::Groups,
        _ => Holds::Values,
    });
    if holds == Holds::Lists {
        let name = name.unwrap_or("?");
        new.lists = of.lists.iter().cloned().chain([Rc::from(name)]).collect();
    }
    let is_same = new.keys == of.keys && new.holds == of.holds && holds != Holds::Lists;
    (!is_same).then(|| table(new))
}

/// A column with this name.
fn column_of(frame: &Frame, name: Option<&str>) -> Value {
    let is_it = |one: &Rc<str>| &**one == "?" || name.is_none_or(|name| &**one == name);
    match column(frame) {
        Value::Series(one) if one.holds == Holds::Values && frame.lists.iter().any(is_it) => {
            Value::Series(Rc::new(Series {
                holds: Holds::Lists,
                ..Series::clone(&one)
            }))
        }
        one => one,
    }
}

/// The rows of one group.
pub(super) fn group(grouped: &Grouped) -> Value {
    let rows = Size::symbol(grouped.members);
    match grouped.is_column {
        true => series(rows, grouped.frame.pandas, None),
        false => table(Frame {
            rows,
            name: None,
            keys: None,
            is_grouped: false,
            waits: None,
            ..grouped.frame.clone()
        }),
    }
}

/// A plain column, by its name.
fn plain() -> Expression {
    Expression::plain()
}

/// The part of `arguments.txt` for a method.
pub(super) fn group_of(of: &Value, name: &str) -> &'static str {
    let part = name.split_once('.').map(|(part, _)| part);
    let is_pandas = match of {
        Value::Frame(one) => one.pandas,
        Value::Series(one) => one.pandas,
        Value::Grouped(one) => one.frame.pandas,
        _ => false,
    };
    match (is_pandas, part) {
        (true, Some("str")) => "pandas.str",
        (true, Some("dt")) => "pandas.dt",
        (true, Some("cat")) => "pandas.cat",
        (true, Some("rolling" | "expanding" | "ewm")) => "pandas.window",
        (false, Some("str")) => "polars.str",
        (false, Some("dt")) => "polars.dt",
        (false, Some("cat")) => "polars.cat",
        (false, Some("list")) => "polars.list",
        (false, Some("struct")) => "polars.struct",
        (false, Some("arr")) => "polars.arr",
        (false, Some("name")) => "polars.name",
        _ => match (is_pandas, of) {
            (true, Value::Frame(_)) => "pandas.frame",
            (true, Value::Series(_)) => "pandas.series",
            (true, _) => "pandas.groups",
            (false, Value::Frame(_)) => "polars.frame",
            (false, Value::Series(_)) => "polars.series",
            (false, Value::Expr(_)) => "polars.expr",
            (false, _) => "polars.groups",
        },
    }
}

/// Types, settings and single values of the packages. None of them does any work.
pub(super) fn is_setting(package: &str, name: &str) -> bool {
    let is_known = has(SETTINGS, name)
        || name.starts_with("Config.")
        || name.starts_with("options.")
        || name.starts_with("offsets.");
    // `pl.List(pl.Int64)`, `pa.int64()`
    let is_type = name.starts_with(char::is_uppercase) && !name.contains('.');
    is_known || is_type && has(TYPES, name) || package == "pyarrow" && has(ARROW, name)
}

/// Those of the names, as in `on="a"` or `on=["a", "b"]`.
fn names_in(cells: &[Cell], value: Option<&Value>) -> Option<Vec<Rc<str>>> {
    let all = match value? {
        Value::Text(_, Some(text)) => return Some(vec![text.clone()]),
        Value::Tuple(all) => all.to_vec(),
        Value::Cell(cell) => cells.get(*cell)?.fixed.clone()?,
        Value::Expr(one) if one.each == 0.0 && one.calls.is_empty() => {
            return Some(vec![one.name.clone()?]);
        }
        _ => return None,
    };
    let mut names = Vec::new();
    for one in &all {
        match one {
            Value::Cell(_) | Value::Tuple(_) => return None,
            one => names.extend(names_in(cells, Some(one))?),
        }
    }
    Some(names)
}

/// The lists above, with the groups of `arguments.txt` that their names are in.
#[cfg(test)]
pub(super) const LISTS: &[(&str, &str)] = &[
    ("pandas polars pyarrow", EACH_ROW),
    ("pandas polars pyarrow", FEWER),
    ("pandas polars pyarrow", DIFFERENT),
    ("pandas polars pyarrow", FIRST),
    ("pandas polars pyarrow", ONE),
    ("pandas polars pyarrow", SORTS),
    ("pandas polars pyarrow", WRITES),
    ("pandas polars pyarrow", ABOUT),
    ("pandas polars pyarrow", WITH_LISTS),
    ("pandas polars pyarrow", WINDOWS),
    ("pandas polars pyarrow", COLUMNS),
];

impl Reader<'_> {
    /// Does what a lazy table still has to do, and returns everything else as it is.
    pub fn finished(&mut self, value: Value) -> Res<Value> {
        let Value::Frame(frame) = &value else {
            return Ok(value);
        };
        let Some(waits) = frame.waits.clone() else {
            return Ok(value);
        };
        self.replay(&waits);
        Ok(table(Frame {
            waits: None,
            ..Frame::clone(frame)
        }))
    }

    /// Goes through all values of a table, so many nanoseconds for each.
    fn cells(&mut self, frame: &Frame, kind: Kind, each: f64) {
        let all = self.symbols.times(&frame.rows, &frame.columns);
        self.charge(kind, &all.scaled(each * NS), frame.name.clone());
    }

    // Functions of the packages

    pub fn call_tables(&mut self, path: &str, given: &Given) -> Res<Value> {
        let (package, name) = path.split_once('.').unwrap_or((path, ""));
        let is_pandas = package != "polars";
        let first = given.all.first().cloned().unwrap_or(Value::None);
        let first = self.finished(first)?;
        // `pl.DataFrame.from_dicts` and the like.
        let name = name.strip_prefix("DataFrame.").unwrap_or(name);
        let name = name.strip_prefix("Table.").unwrap_or(name);
        let name = name.strip_prefix("csv.").unwrap_or(name);
        let name = name.strip_prefix("polynomial.").unwrap_or(name);
        for (names, each) in READERS {
            if has(names, name) {
                return self.read_table(name, each, is_pandas, given);
            }
        }
        if package == "polars" && has(COLUMNS, name) && !given.is_true("eager") {
            return self.make_expression(name, given);
        }
        Ok(match name {
            "DataFrame" | "LazyFrame" | "from_dict" | "from_dicts" | "from_records" | "table"
            | "from_pydict" | "from_pylist" | "from_pandas" | "from_arrow" | "from_numpy"
            | "json_normalize" | "from_arrays" => {
                let mut frame = self.make_table(&first, is_pandas, given)?;
                frame.pandas = is_pandas;
                frame.waits = (name == "LazyFrame").then(Rc::default);
                table(frame)
            }
            "Series" | "Index" | "array" | "Categorical" | "DatetimeIndex" | "chunked_array" => {
                // `pl.Series("name", values)`
                let is_named = matches!(first, Value::Text(..) | Value::None | Value::Small(_));
                let data = match is_named && !is_pandas {
                    true => given.named("values").cloned().unwrap_or(Value::None),
                    false => first,
                };
                let index = given.named("index").filter(|_| name == "Series").cloned();
                let index = index.and_then(|index| self.size(&index));
                let (size, _, over) = match (&data, index) {
                    (Value::None, None) => (Size::default(), Value::None, None),
                    // One value for all of them.
                    (Value::None | Value::Number(_) | Value::Small(_), Some(index)) => {
                        (index, Value::None, None)
                    }
                    (data, _) => self.all_of(data)?,
                };
                self.charge(Kind::Compute, &size.scaled(30.0 * NS), over.clone());
                series(size, is_pandas, over)
            }
            "concat" | "concat_tables" => self.concat(&first, is_pandas, given)?,
            "merge" | "merge_asof" => match &first {
                Value::Frame(one) => {
                    let one = one.clone();
                    self.join_tables(&one, name, &given.skip(1))?
                }
                _ => return self.stop_at_call(name),
            },
            "to_datetime" | "to_numeric" | "to_timedelta" | "isna" | "isnull" | "notna"
            | "notnull" | "cut" | "qcut" | "unique" | "factorize" | "pivot_table" | "melt"
            | "pivot" => {
                if !self.is_large(&first) {
                    return Ok(match &first {
                        Value::Frame(_) | Value::Series(_) => first,
                        _ => Value::VALUE,
                    });
                }
                let of = match &first {
                    Value::Frame(_) | Value::Series(_) => first.clone(),
                    other => {
                        let (size, _, over) = self.all_of(other)?;
                        series(size, true, over)
                    }
                };
                match name {
                    "pivot_table" | "melt" | "pivot" => {
                        return self.call_method(&of, name, &given.skip(1));
                    }
                    "unique" => return self.call_method(&of, name, &Given::default()),
                    _ => {}
                }
                let all = self.volume(&of);
                match name {
                    "qcut" => self.sort(&all, 8.0, None),
                    _ => self.charge(Kind::Compute, &all.scaled(30.0 * NS), None),
                }
                match name {
                    "factorize" => {
                        let rows = self.size(&of).unwrap_or_else(Size::one);
                        let part = series(self.part_of(&rows), true, None);
                        Value::Tuple([of, part].into())
                    }
                    _ => of,
                }
            }
            "get_dummies" => match &first {
                Value::Frame(frame) => self.dummies(frame),
                Value::Series(one) => {
                    let one = frame(one.rows.clone(), Size::one(), one.name.clone());
                    self.dummies(&Frame {
                        pandas: is_pandas,
                        ..one
                    })
                }
                _ => return self.stop_at_call(name),
            },
            "crosstab" => {
                let rows = self.size(&first).unwrap_or_else(Size::one);
                self.charge(Kind::Group, &rows.scaled(100.0 * NS), None);
                self.wide(&frame(rows, Size::one(), None).with_kind(true))
            }
            "date_range" | "bdate_range" | "period_range" | "timedelta_range"
            | "datetime_range" | "int_range" | "arange" => {
                let size = match (given.named("periods"), name) {
                    (Some(count), _) => self.as_number(&count.clone()),
                    (_, "int_range" | "arange") => {
                        let range = self.call_builtin("range", &stepped(given))?;
                        self.size(&range).unwrap_or_else(Size::one)
                    }
                    // From one date to another, both written in the code.
                    _ if given.every().all(|one| one.literal().is_some()) => Size::of(1_000.0),
                    _ => self.any(Why::Number),
                };
                self.charge(Kind::Compute, &size.scaled(5.0 * NS), None);
                series(size, is_pandas, None)
            }
            "ones" | "zeros" | "repeat" => {
                let count = given.named("n").cloned().unwrap_or(Value::None);
                let count = self.as_number(&count);
                self.charge(Kind::Compute, &count.scaled(NS), None);
                series(count, false, None)
            }
            "collect_all" => {
                let fixed = match &first {
                    Value::Cell(cell) => self.cells[*cell].fixed.clone(),
                    Value::Tuple(all) => Some(all.to_vec()),
                    _ => None,
                };
                let Some(fixed) = fixed else {
                    return self.stop_at_call(name);
                };
                let mut all = Vec::new();
                for one in fixed {
                    all.push(self.finished(one)?);
                }
                self.written_list(all)
            }
            "NamedAgg" => Value::Tuple(given.every().cloned().collect()),
            "parquet.write_table" | "write_csv" | "feather.write_feather" => {
                self.through(given, 5.0, Kind::Save);
                Value::None
            }
            _ => return self.call_unknown(&Value::known(path), path, given),
        })
    }

    fn read_table(&mut self, name: &str, each: f64, is_pandas: bool, given: &Given) -> Res<Value> {
        let first = given.all.first().or_else(|| given.every().next());
        let first = first.cloned().unwrap_or(Value::None);
        let Some(content) = self.content_of(&first) else {
            return self.stop(Why::Holds("this file".to_owned()));
        };
        let mut rows = content.lines.clone();
        for most in ["nrows", "n_rows"] {
            if let Some(most) = given
                .named(most)
                .filter(|most| !matches!(most, Value::None))
            {
                rows = self.as_number(&most.clone());
            }
        }
        // A file of one row for each line has more than one column, also if nobody counted.
        let columns = content.columns.clone();
        let made = Frame {
            pandas: is_pandas,
            ..frame(rows.clone(), columns, content.name.clone())
        };
        let ((), charges) = self.aside(|reader| {
            reader.cells(&made, Kind::Through, each);
            Ok(())
        })?;
        if name.starts_with("scan") {
            return Ok(table(Frame {
                waits: Some(Rc::new(charges)),
                ..made
            }));
        }
        self.replay(&charges);
        if let Some(chunk) = given
            .named("chunksize")
            .filter(|one| !matches!(one, Value::None))
        {
            let Some(chunk) = chunk.exact().filter(|chunk| *chunk >= 1.0) else {
                return self.stop(Why::Number);
            };
            let part = table(Frame {
                rows: Size::of(chunk),
                name: None,
                ..made
            });
            return Ok(Value::items(
                rows.scaled(1.0 / chunk),
                part,
                content.name.clone(),
            ));
        }
        Ok(table(made))
    }

    /// A table out of lists, dicts or arrays.
    fn make_table(&mut self, data: &Value, is_pandas: bool, given: &Given) -> Res<Frame> {
        let named = given.named("columns").or(given.named("schema")).cloned();
        let columns = match named {
            Some(Value::Cell(cell)) => Some(self.size_of_cell(cell)),
            Some(Value::Tuple(all)) => Some(Size::of(all.len() as f64)),
            _ => None,
        };
        let few = Size::of(5.0);
        let (rows, own, each) = match data {
            // Only names of rows, or one value for all of them.
            Value::None | Value::Number(_) | Value::Small(_)
                if let Some(index) = given.named("index").cloned() =>
            {
                let Some(rows) = self.size(&index) else {
                    return self.stop_at_call("DataFrame");
                };
                (rows, few, 5.0)
            }
            Value::None => (Size::default(), few, 0.0),
            Value::Frame(frame) => return Ok(Frame::clone(frame)),
            Value::Array(shape) => {
                let rows = shape.first().cloned().unwrap_or_else(Size::one);
                (rows, shape.get(1).cloned().unwrap_or_else(Size::one), 5.0)
            }
            Value::Series(one) => (one.rows.clone(), Size::one(), 5.0),
            Value::Cell(cell) if self.cells[*cell].is == Is::Dict => {
                let found = self.cells[*cell].clone();
                let mut rows = Size::default();
                let mut count = found.size.clone();
                for value in found.fields.values() {
                    let one = self.size(value).unwrap_or_else(Size::one);
                    rows = self.larger(&one, &rows);
                    count = count.plus(&Size::one());
                }
                if let Some(item) = &found.item {
                    // `{key: [values]}`, or one row for each key.
                    let one = self.size(item).unwrap_or_else(Size::one);
                    rows = self.larger(&one, &rows);
                    match given.named("orient").map(Value::literal) {
                        Some(Some("index")) => std::mem::swap(&mut rows, &mut count),
                        None | Some(Some("columns")) => {}
                        Some(_) => return self.stop_at_call("orient"),
                    }
                }
                // One value for each place of the index.
                if let Some(index) = given.named("index").cloned() {
                    let index = self.size(&index).unwrap_or_else(Size::one);
                    rows = self.larger(&index, &rows);
                }
                (rows, count, 40.0)
            }
            data => {
                let (rows, item, _) = self.all_of(data)?;
                let own = match &item {
                    Value::Cell(_) | Value::Tuple(_) => self.size(&item),
                    Value::Array(shape) => shape.first().cloned(),
                    _ => None,
                };
                match own {
                    // A few columns next to each other.
                    Some(own)
                        if !is_pandas
                            && !self.symbols.is_large(&rows)
                            && self.symbols.is_large(&own) =>
                    {
                        (own, rows, 100.0)
                    }
                    own => (rows, own.unwrap_or(few), 100.0),
                }
            }
        };
        let made = frame(rows, columns.unwrap_or(own), None);
        self.cells(&made, Kind::Compute, each);
        Ok(made)
    }

    fn concat(&mut self, parts: &Value, is_pandas: bool, given: &Given) -> Res<Value> {
        let is_wide = match (given.named("axis"), given.named("how")) {
            (Some(axis), _) => match self.axis(axis) {
                Some(axis) => axis,
                None => return self.stop_at_call("concat"),
            },
            (_, Some(how)) => match how.literal() {
                Some("horizontal") => true,
                Some("vertical" | "vertical_relaxed" | "diagonal" | "diagonal_relaxed") => false,
                _ => return self.stop_at_call("concat"),
            },
            _ => false,
        };
        let mut holds = Holds::Values;
        let fixed = match parts {
            Value::Cell(cell) => self.cells[*cell].fixed.clone(),
            Value::Tuple(all) => Some(all.to_vec()),
            _ => None,
        };
        let all = match fixed {
            Some(fixed) => fixed.into_iter().map(|one| (Size::one(), one)).collect(),
            None => {
                let (count, item, _) = self.all_of(parts)?;
                let item = match &item {
                    // `pd.concat({"a": first, "b": second})`
                    Value::Text(..) => match parts {
                        Value::Cell(cell) => self.cells[*cell].item.clone().unwrap_or(item),
                        _ => item,
                    },
                    _ => item,
                };
                vec![(count, item)]
            }
        };
        let (mut rows, mut columns) = (Size::default(), Size::default());
        let mut waits: Option<Vec<Charge>> = None;
        for (count, one) in all {
            let (own_rows, own_columns) = match &one {
                Value::Frame(frame) => {
                    holds = holds.max(frame.holds);
                    if let Some(own) = &frame.waits {
                        self.spend(own.len())?;
                        waits.get_or_insert_default().extend(own.iter().cloned());
                    }
                    (frame.rows.clone(), frame.columns.clone())
                }
                Value::Series(series) => (series.rows.clone(), Size::one()),
                Value::None => continue,
                Value::Small(_) => (Size::of(FEW), Size::of(5.0)),
                Value::Unknown(_) if self.is_large(&one) => return self.stop_at_call("concat"),
                Value::Unknown(_) => (Size::of(FEW), Size::of(5.0)),
                _ => return self.stop_at_call("concat"),
            };
            if is_wide {
                rows = self.larger(&own_rows, &rows);
                columns = columns.plus(&self.symbols.times(&count, &own_columns));
            } else {
                let all = self.symbols.times(&count, &own_rows);
                rows = rows.plus(&self.symbols.amount(&all));
                columns = self.larger(&own_columns, &columns);
            }
            // Each part has some work of its own.
            self.charge(Kind::Compute, &count.scaled(2e4 * NS), None);
        }
        let made = Frame {
            pandas: is_pandas,
            waits: waits.map(Rc::new),
            holds,
            ..frame(rows, columns, None)
        };
        self.cells(&made, Kind::Compute, 2.0);
        Ok(table(made))
    }

    /// A column for each different value.
    fn dummies(&mut self, of: &Frame) -> Value {
        let columns = self.part_of(&of.rows);
        let made = Frame {
            columns,
            ..of.clone()
        };
        self.cells(&made, Kind::Compute, 1.0);
        table(made)
    }

    fn make_expression(&mut self, name: &str, given: &Given) -> Res<Value> {
        let mut made = plain();
        for value in given.every().cloned().collect::<Vec<_>>() {
            for one in self.expressions(&value)? {
                made = both(&made, &one);
            }
        }
        made.is_one = has(ONE, name) || name == "lit";
        made.name = match &given.all[..] {
            [one] if made.each == 0.0 || has(ONE, name) => one.literal().map(Rc::from),
            _ => None,
        };
        made.count = match name {
            "all" | "exclude" if given.all.is_empty() || name == "exclude" => 5.0,
            "col" => made.count.max(given.every().count() as f64),
            _ => 1.0,
        };
        Ok(Value::Expr(Rc::new(made)))
    }

    /// All expressions in an argument, such as in a list of them.
    fn expressions(&mut self, value: &Value) -> Res<Vec<Expression>> {
        Ok(match value {
            Value::Expr(one) => vec![Expression::clone(one)],
            Value::Text(..) => vec![plain()],
            Value::Tuple(all) => {
                let mut found = Vec::new();
                for one in all.iter() {
                    found.extend(self.expressions(one)?);
                }
                found
            }
            Value::Cell(cell) => {
                let fixed = self.cells[*cell].fixed.clone();
                let mut all = fixed.unwrap_or_default();
                all.extend(self.cells[*cell].fields.values().cloned());
                let mut found = Vec::new();
                if all.is_empty() {
                    // `[pl.col(name) for name in names]`
                    let size = self.size_of_cell(*cell);
                    let item = self.cells[*cell].item.clone();
                    if let (Some(Value::Expr(_) | Value::Text(..)), true) =
                        (&item, self.symbols.is_large(&size))
                    {
                        return self.stop(Why::Different);
                    }
                    if let Some(Value::Expr(one)) = &item {
                        let mut one = Expression::clone(one);
                        let count = size.number().unwrap_or(5.0).max(1.0);
                        one.each *= count;
                        one.count = count;
                        one.name = None;
                        return Ok(vec![one]);
                    }
                    all.extend(item);
                }
                for one in all {
                    if !matches!(one, Value::Cell(inner) if inner == *cell) {
                        found.extend(self.expressions(&one)?);
                    }
                }
                found
            }
            Value::Items(items) => self.expressions(&items.item)?,
            _ => Vec::new(),
        })
    }

    /// Does the work of expressions for the rows of a table, which can be in groups.
    fn run_expressions(
        &mut self,
        all: &[Expression],
        rows: &Size,
        groups: Option<(Symbol, Symbol)>,
        over: &Name,
    ) -> Res<()> {
        let each: f64 = all.iter().map(|one| one.each).sum();
        self.charge(Kind::Compute, &rows.scaled((each + 1.0) * NS), over.clone());
        for one in all {
            if one.sorts {
                self.sort(rows, 6.0, over.clone());
            }
            if groups.is_some() && one.calls.iter().any(|(_, is_each)| *is_each) {
                // It can get each value or each group.
                return self.stop_at_call("map_elements");
            }
            for (function, is_each) in &one.calls {
                let (turns, item) = match (is_each, groups) {
                    (true, _) => (rows.clone(), Value::VALUE),
                    (false, Some((groups, members))) => (
                        Size::symbol(groups),
                        series(Size::symbol(members), false, None),
                    ),
                    (false, None) => (Size::one(), series(rows.clone(), false, over.clone())),
                };
                self.each_call(&turns, over.clone(), function, &Given::of(item))?;
            }
        }
        Ok(())
    }

    // Methods

    /// What a call takes however small its table is. That counts in a loop.
    fn each_time(&mut self, of: &Value, name: &str) {
        /// Polars starts its threads when it gets its first work.
        const FIRST: f64 = 7e6;
        let (frame, kind) = match of {
            Value::Frame(frame) => {
                let kind = match name {
                    "join" | "merge" | "join_asof" | "merge_asof" => Kind::Match,
                    "group_by" | "groupby" | "pivot" | "pivot_table" | "unique"
                    | "drop_duplicates" | "value_counts" => Kind::Group,
                    name if has(SORTS, name) => Kind::Sort,
                    _ => Kind::Compute,
                };
                (&**frame, kind)
            }
            Value::Grouped(grouped) => (&grouped.frame, Kind::Group),
            Value::Series(one) => {
                let each = if one.pandas { 5e4 } else { 1e4 };
                return self.charge(Kind::Compute, &Size::of(each * NS), one.name.clone());
            }
            _ => return self.work(2_000.0 * NS),
        };
        let first = match self.has_tables || frame.pandas || !self.loops.is_empty() {
            true => 0.0,
            false => FIRST,
        };
        self.has_tables |= !frame.pandas;
        self.charge(kind, &Size::of((3e5 + first) * NS), frame.name.clone());
    }

    pub fn call_on_table(&mut self, of: &Value, name: &str, given: &Given) -> Res<Value> {
        self.each_time(of, name);
        match of {
            Value::Expr(one) => self.call_on_expression(one, name, given),
            Value::Series(one) => self.call_on_series(one, name, given),
            Value::Grouped(one) => match one.frame.waits.clone() {
                Some(waits) => {
                    let eager = Grouped {
                        frame: Frame {
                            waits: None,
                            ..one.frame.clone()
                        },
                        ..Grouped::clone(one)
                    };
                    let done = self.aside(|reader| reader.call_on_groups(&eager, name, given))?;
                    // All that waits is written down again for each table.
                    self.spend(waits.len())?;
                    Ok(later(done.0, &waits, done.1))
                }
                None => self.call_on_groups(one, name, given),
            },
            Value::Frame(one) => match one.waits.clone() {
                Some(_) if matches!(name, "collect" | "collect_async" | "fetch" | "profile") => {
                    self.finished(of.clone())
                }
                Some(_) if name.starts_with("sink") => {
                    let of = self.finished(of.clone())?;
                    self.call_on_table(&of, name, given)
                }
                Some(waits) => {
                    let eager = Frame {
                        waits: None,
                        ..Frame::clone(one)
                    };
                    let done = self.aside(|reader| reader.call_on_frame(&eager, name, given))?;
                    // All that waits is written down again for each table.
                    self.spend(waits.len())?;
                    Ok(later(done.0, &waits, done.1))
                }
                None if name == "collect" => Ok(of.clone()),
                None => self.call_on_frame(one, name, given),
            },
            _ => self.stop_at_call(name),
        }
    }

    fn call_on_frame(&mut self, of: &Frame, name: &str, given: &Given) -> Res<Value> {
        if of.holds == Holds::Groups && !has(WITH_LISTS, name) {
            return self.stop(Why::Different);
        }
        let made = match self.on_frame(of, name, given)? {
            Value::Frame(made) => Frame::clone(&made),
            other => return Ok(other),
        };
        if matches!(name, "join" | "merge" | "join_asof" | "pipe") {
            return Ok(table(made));
        }
        let keys = of.keys.clone();
        let is_free = |names: Option<Vec<Rc<str>>>| match (names, &of.keys) {
            (Some(names), Some(keys)) => !keys.iter().any(|key| names.contains(key)),
            _ => false,
        };
        let subset = names_in(&self.cells, given.named("subset"));
        let keys = match name {
            "filter" | "remove" | "query" | "sort" | "sort_values" | "sort_index" | "head"
            | "tail" | "limit" | "slice" | "top_k" | "bottom_k" | "nlargest" | "nsmallest"
            | "drop_nulls" | "dropna" | "lazy" | "copy" | "clone" | "reset_index" | "set_index"
            | "to_pandas" | "cache" | "rechunk" | "round" | "select_dtypes" | "with_row_index" => {
                keys
            }
            "with_columns" | "with_columns_seq" | "assign" => {
                let mut names: Option<Vec<Rc<str>>> = Some(Vec::new());
                for one in given.all.iter().chain(&given.rest) {
                    let found = self.expressions(one)?;
                    let more: Option<Vec<_>> = found.into_iter().map(|one| one.name).collect();
                    names = names.zip(more).map(|(all, more)| [all, more].concat());
                }
                let named = given.named.iter().map(|(name, _)| name.clone());
                let names = names.map(|all| all.into_iter().chain(named).collect());
                keys.filter(|_| is_free(names))
            }
            "select" => {
                let mut names = Vec::new();
                for one in &given.all {
                    names.extend(names_in(&self.cells, Some(one)).unwrap_or_default());
                }
                keys.filter(|keys| keys.iter().all(|key| names.contains(key)))
            }
            "drop" => {
                let first = given.all.first().or(given.named("columns"));
                keys.filter(|_| given.all.len() < 2 && is_free(names_in(&self.cells, first)))
            }
            "unique" | "drop_duplicates" => subset.map(Into::into),
            _ => None,
        };
        let is_loose = match name {
            "set_index" => {
                let by = names_in(&self.cells, given.named("keys"));
                let is_single = |by: Vec<Rc<str>>| {
                    let own = of.keys.as_ref();
                    own.is_some_and(|own| own.iter().all(|key| by.contains(key)))
                };
                !by.is_some_and(is_single)
            }
            "reset_index" => false,
            _ => of.is_loose,
        };
        let holds = match name {
            "explode" => Holds::Values,
            _ => made.holds.max(of.holds),
        };
        Ok(table(Frame {
            keys,
            holds,
            is_loose,
            ..made
        }))
    }

    fn on_frame(&mut self, of: &Frame, name: &str, given: &Given) -> Res<Value> {
        let first = given.all.first().cloned();
        let same = || of.clone();
        let speed = if of.pandas { 4.0 } else { 1.5 };
        let with_rows = |rows: Size| table(Frame { rows, ..of.clone() });
        Ok(match name {
            "select" | "with_columns" | "select_seq" | "with_columns_seq" | "assign" => {
                let mut all = Vec::new();
                let mut count = 0.0;
                let mut with = same();
                for (new, value) in &given.named {
                    self.spend(with.lists.len())?;
                    let value = match value.is_function() {
                        // `df.assign(total=lambda df: …)`
                        true => self.call(value, Given::of(table(with.clone())))?,
                        false => value.clone(),
                    };
                    if let Value::Series(one) = &value
                        && let Some(Value::Frame(new)) = with_column(&with, Some(new), one.holds)
                    {
                        with = Frame::clone(&new);
                    }
                }
                for value in given.every().cloned().collect::<Vec<_>>() {
                    let found = self.expressions(&value)?;
                    count += found.iter().map(|one| one.count).sum::<f64>().max(1.0);
                    all.extend(found);
                }
                self.run_expressions(&all, &of.rows, None, &of.name)?;
                let mut made = with;
                if name.starts_with("select") {
                    made.columns = Size::of(count);
                    if !all.is_empty() && all.iter().all(|one| one.is_one) {
                        made.rows = Size::one();
                    }
                } else {
                    made.columns = of.columns.plus(&Size::of(count));
                }
                table(made)
            }
            "filter" | "query" => {
                let mut picks = Picks::Part;
                let mut all = Vec::new();
                for value in given.every().cloned().collect::<Vec<_>>() {
                    match &value {
                        Value::Series(one) if one.picks == Picks::Same => picks = Picks::Same,
                        // `df.query("shop == @shop")`
                        Value::Text(_, text) => {
                            let text = text.as_deref().unwrap_or("==@");
                            if text.contains("==") && text.contains('@') {
                                picks = Picks::Same;
                            }
                        }
                        _ => {}
                    }
                    let found = self.expressions(&value)?;
                    if found.iter().any(|one| one.picks == Picks::Same) {
                        picks = Picks::Same;
                    }
                    all.extend(found);
                }
                self.run_expressions(&all, &of.rows, None, &of.name)?;
                self.cells(of, Kind::Compute, speed);
                with_rows(self.picked(&of.rows, picks))
            }
            "sort" | "sort_values" | "sort_index" | "rank" => {
                let key = given.named("key").filter(|key| !matches!(key, Value::None));
                if let Some(key) = key.cloned() {
                    self.call(&key, Given::of(column(of)))?;
                }
                self.sort(&of.rows, 8.0, of.name.clone());
                self.cells(of, Kind::Compute, speed);
                table(same())
            }
            "head" | "tail" | "limit" | "sample" | "nlargest" | "nsmallest" | "top_k"
            | "bottom_k" | "slice" => {
                let named = ["n", "k", "length"];
                let count = named.iter().find_map(|name| given.named(name)).cloned();
                let share = given.named("frac").or(given.named("fraction")).cloned();
                if !matches!(name, "head" | "tail" | "limit" | "slice") {
                    self.cells(of, Kind::Compute, speed);
                }
                let rows = match (count, share, name) {
                    (Some(Value::None), _, _) => of.rows.clone(),
                    (Some(count), _, _) => {
                        let count = self.as_number(&count);
                        match count.number() {
                            Some(count) if count < 0.0 => of.rows.clone(),
                            None => {
                                let count = self.symbols.amount(&count);
                                self.smaller(&count, &of.rows)
                            }
                            _ => self.smaller(&count, &of.rows),
                        }
                    }
                    (None, Some(share), _) => match share.exact() {
                        Some(share) => of.rows.scaled(share),
                        None => self.part_of(&of.rows),
                    },
                    (None, None, "slice") => of.rows.clone(),
                    (None, None, "sample") => Size::one(),
                    _ => Size::of(5.0),
                };
                with_rows(rows)
            }
            "group_by" | "groupby" | "group_by_dynamic" | "resample" => {
                let mut all = Vec::new();
                for value in given.every().cloned().collect::<Vec<_>>() {
                    all.extend(self.expressions(&value)?);
                    if self.has_function(&value, 0) {
                        // `df.groupby(lambda index: …)`
                        self.each_call(&of.rows, None, &value, &Given::of(Value::VALUE))?;
                    }
                }
                let by = match (name, given.named("by")) {
                    ("groupby", by) => names_in(&self.cells, by),
                    ("group_by", _) => {
                        let mut names: Option<Vec<Rc<str>>> = Some(Vec::new());
                        for one in &given.all {
                            let more = names_in(&self.cells, Some(one));
                            names = names.zip(more).map(|(all, more)| [all, more].concat());
                        }
                        let named = given.named.iter().map(|(name, _)| name.clone());
                        let named = named.filter(|name| &**name != "maintain_order");
                        let rest = given.rest.is_none();
                        names
                            .filter(|_| rest)
                            .map(|all| all.into_iter().chain(named).collect())
                    }
                    _ => None,
                };
                self.run_expressions(&all, &of.rows, None, &of.name)?;
                self.charge(Kind::Group, &of.rows.scaled(30.0 * NS), of.name.clone());
                self.groups(of, false, by.map(Into::into))
            }
            "partition_by" => {
                self.charge(Kind::Group, &of.rows.scaled(30.0 * NS), of.name.clone());
                let Value::Grouped(grouped) = self.groups(of, false, None) else {
                    return self.stop_at_call(name);
                };
                let count = Size::symbol(grouped.groups);
                self.list(count, group(&grouped), of.name.clone())
            }
            "join" | "merge" | "join_asof" => self.join_tables(of, name, given)?,
            "vstack" | "extend" | "append" => {
                let list = self.written_list(vec![table(same()), first.unwrap_or(Value::None)]);
                self.concat(&list, of.pandas, &Given::default())?
            }
            "iterrows" | "itertuples" | "iter_rows" | "rows" | "to_dicts" | "to_pylist"
            | "to_records" => {
                let each = match name {
                    "iterrows" => 20_000.0,
                    "to_dicts" | "to_pylist" => 1_000.0,
                    _ => 500.0,
                };
                self.charge(Kind::Loops, &of.rows.scaled(each * NS), of.name.clone());
                let pair = Value::Tuple([Value::VALUE, Value::ROW].into());
                let item = if name == "iterrows" { pair } else { Value::ROW };
                match name {
                    "iterrows" | "itertuples" | "iter_rows" => {
                        Value::items(of.rows.clone(), item, of.name.clone())
                    }
                    _ => self.list(of.rows.clone(), item, of.name.clone()),
                }
            }
            "to_dict" | "to_pydict" => {
                let orient = match given.named("orient") {
                    None => String::new(),
                    Some(one) => match one.literal() {
                        Some(orient) => orient.to_owned(),
                        None => return self.stop_at_call(name),
                    },
                };
                self.cells(of, Kind::Loops, 60.0);
                match &orient[..] {
                    "records" => self.list(of.rows.clone(), Value::ROW, of.name.clone()),
                    "split" | "tight" => return self.stop_at_call(name),
                    // By row.
                    "index" => {
                        let made = self.cell(Is::Dict, of.rows.clone(), Some(Value::ROW));
                        if let Value::Cell(cell) = made {
                            self.cells[cell].key = Some(Value::VALUE);
                            self.cells[cell].name.clone_from(&of.name);
                        }
                        made
                    }
                    orient => {
                        let is_list = !of.pandas || orient == "list";
                        let is = if is_list { Is::List } else { Is::Dict };
                        let column = self.cell(is, of.rows.clone(), Some(Value::VALUE));
                        if let Value::Cell(cell) = column {
                            self.cells[cell].name.clone_from(&of.name);
                        }
                        let made = self.cell(Is::Dict, of.columns.clone(), Some(column));
                        if let Value::Cell(cell) = made {
                            self.cells[cell].key = Some(Value::text());
                        }
                        made
                    }
                }
            }
            "items" | "iter_columns" | "itercolumns" => {
                let item = match name {
                    "items" => Value::Tuple([Value::text(), column(of)].into()),
                    _ => column(of),
                };
                Value::items(of.columns.clone(), item, of.name.clone())
            }
            "iter_slices" | "to_batches" => {
                let each = match given.named("n_rows").map(Value::exact) {
                    None => 10_000.0,
                    Some(Some(each)) if each >= 1.0 => each,
                    Some(_) => return self.stop(Why::Number),
                };
                let part = with_rows(Size::of(each));
                Value::items(of.rows.scaled(1.0 / each), part, of.name.clone())
            }
            "get_columns" => {
                let list = column(of);
                self.list(of.columns.clone(), list, None)
            }
            "get_column" | "to_series" | "pop" | "get" | "column" | "drop_in_place" => {
                column_of(of, first.as_ref().and_then(Value::literal))
            }
            "row" => Value::ROW,
            "apply" => {
                let function = first.unwrap_or(Value::None);
                let by_row = given
                    .named("axis")
                    .map_or(Some(false), |axis| self.axis(axis));
                let Some(by_row) = by_row else {
                    return self.stop_at_call(name);
                };
                if function.literal().is_some() {
                    self.cells(of, Kind::Compute, speed);
                    let rows = if by_row { &of.rows } else { &of.columns };
                    return Ok(series(rows.clone(), true, None));
                }
                if !by_row {
                    let one = self.with_others(column(of), given)?;
                    self.each_call(&of.columns.clone(), None, &function, &one)?;
                    return Ok(table(same()));
                }
                self.charge(Kind::Loops, &of.rows.scaled(10_000.0 * NS), of.name.clone());
                let one = self.with_others(Value::ROW, given)?;
                let made = self.each_call(&of.rows, of.name.clone(), &function, &one)?;
                self.column_made(column(of), &made)
            }
            "map_rows" => {
                let function = first.unwrap_or(Value::None);
                self.each_call(&of.rows, of.name.clone(), &function, &Given::of(Value::ROW))?;
                table(same())
            }
            "applymap" | "map" => {
                let function = first.unwrap_or(Value::None);
                let all = self.symbols.times(&of.rows, &of.columns);
                self.each_call(&all, of.name.clone(), &function, &Given::of(Value::VALUE))?;
                table(same())
            }
            "pipe" | "map_batches" => {
                let Some(function) = first else {
                    return self.stop_at_call(name);
                };
                let mut own = match name {
                    "pipe" => given.skip(1),
                    _ => Given::default(),
                };
                own.all.insert(0, table(same()));
                self.call(&function, own)?
            }
            "agg" | "aggregate" | "transform" => {
                for value in given.every().cloned().collect::<Vec<_>>() {
                    if self.run_functions(&value, &of.columns, &column(of))? && name != "transform"
                    {
                        return self.stop_at_call(name);
                    }
                }
                self.cells(of, Kind::Compute, speed * 2.0);
                match name {
                    "transform" => table(same()),
                    _ => with_rows(Size::one()),
                }
            }
            "to_numpy" => {
                self.cells(of, Kind::Compute, 1.0);
                Value::Array([of.rows.clone(), of.columns.clone()].into())
            }
            "to_arrow" | "to_struct" => table(same()),
            "melt" | "unpivot" | "stack" => {
                self.cells(of, Kind::Compute, 5.0);
                table(
                    Frame {
                        columns: Size::of(3.0),
                        ..frame(self.symbols.times(&of.rows, &of.columns), Size::one(), None)
                    }
                    .with_kind(of.pandas),
                )
            }
            "pivot" | "pivot_table" | "unstack" => {
                self.charge(Kind::Group, &of.rows.scaled(150.0 * NS), of.name.clone());
                for value in given.every().cloned().collect::<Vec<_>>() {
                    if let Value::Function(_) = value {
                        return self.stop_at_call(name);
                    }
                }
                self.wide(of)
            }
            "explode" => {
                let whole = match of.rows.terms().next().and_then(|(term, _)| term.only()) {
                    Some((symbol, 1)) if of.is_grouped => self.symbols.whole(symbol),
                    _ if of.holds == Holds::Groups => return self.stop(Why::Different),
                    _ => of.rows.scaled(FEW),
                };
                self.charge(Kind::Compute, &whole.scaled(10.0 * NS), of.name.clone());
                table(Frame {
                    rows: whole,
                    is_grouped: false,
                    ..of.clone()
                })
            }
            "value_counts" => {
                self.charge(Kind::Group, &of.rows.scaled(40.0 * NS), of.name.clone());
                let rows = self.part_of(&of.rows);
                series(rows, of.pandas, None)
            }
            "to_dummies" => self.dummies(of),
            "transpose" => {
                self.cells(of, Kind::Compute, 10.0);
                table(Frame {
                    rows: of.columns.clone(),
                    columns: of.rows.clone(),
                    ..of.clone()
                })
            }
            "corr" | "cov" => {
                let all = self.symbols.times(&of.rows, &of.columns);
                let all = self.symbols.times(&all, &of.columns);
                self.charge(Kind::Compute, &all.scaled(3.0 * NS), of.name.clone());
                with_rows(of.columns.clone())
            }
            "plot" | "hist" | "boxplot" | "plot.line" | "plot.bar" | "plot.barh" | "plot.hist"
            | "plot.scatter" | "plot.area" | "plot.box" | "plot.pie" | "plot.kde" => {
                self.draw(
                    &of.rows.clone(),
                    if name.contains("bar") {
                        50_000.0
                    } else {
                        100.0
                    },
                );
                Value::object("matplotlib")
            }
            "describe" => {
                self.cells(of, Kind::Compute, 50.0);
                with_rows(Size::of(9.0))
            }
            "item" => Value::VALUE,
            "upsample" | "asfreq" | "set_columns" | "sql" => return self.stop_at_call(name),
            "is_empty" => Value::Bool(None),
            "collect_schema" => Value::VALUE,
            _ if name.starts_with("rolling.") || name.starts_with("expanding.") => {
                self.window(name, &of.rows, given)?;
                self.cells(of, Kind::Compute, 20.0);
                table(same())
            }
            _ if has(WINDOWS, name) => {
                self.check_window(given)?;
                method(&table(same()), name)
            }
            _ if has(EACH_ROW, name) => {
                if has(
                    "drop rename lazy copy clone reset_index set_index cast astype",
                    name,
                ) {
                    self.cells(of, Kind::Compute, 0.3);
                } else {
                    self.cells(of, Kind::Compute, speed);
                }
                let mut made = same();
                match name {
                    "lazy" => made.waits = Some(Rc::default()),
                    "to_pandas" => made.pandas = true,
                    _ => {}
                }
                table(made)
            }
            _ if has(FEWER, name) => {
                self.cells(of, Kind::Compute, speed);
                with_rows(of.rows.scaled(0.9))
            }
            _ if has(DIFFERENT, name) => {
                self.charge(Kind::Group, &of.rows.scaled(40.0 * NS), of.name.clone());
                let rows = self.part_of(&of.rows);
                table(Frame {
                    rows,
                    is_grouped: true,
                    ..of.clone()
                })
            }
            _ if has(ONE, name) => {
                self.cells(of, Kind::Compute, speed);
                let across = given.named("axis").filter(|_| of.pandas);
                match across.map_or(Some(false), |axis| self.axis(axis)) {
                    Some(true) => return Ok(series(of.rows.clone(), true, of.name.clone())),
                    Some(false) => {}
                    None => return self.stop_at_call(name),
                }
                match of.pandas {
                    true => series(of.columns.clone(), true, None),
                    false => with_rows(Size::one()),
                }
            }
            _ if has(WRITES, name) => {
                let each = match name {
                    name if name.contains("parquet") || name.contains("ipc") => 5.0,
                    name if name.contains("excel") => 2_000.0,
                    _ if of.pandas => 150.0,
                    _ => 20.0,
                };
                self.cells(of, Kind::Save, each);
                let all = self.symbols.times(&of.rows, &of.columns);
                match given.all.is_empty() {
                    true => Value::Text(all.scaled(8.0), None),
                    false => Value::None,
                }
            }
            _ if has(ABOUT, name) => Value::VALUE,
            _ => return self.unless_small(&of.rows.clone(), name, given),
        })
    }

    /// Nobody knows this method. That only matters if there can be many rows.
    fn unless_small(&mut self, rows: &Size, name: &str, given: &Given) -> Res<Value> {
        for value in given.every().cloned().collect::<Vec<_>>() {
            if self.is_large(&value) {
                return self.stop_at_call(name);
            }
        }
        match self.symbols.is_large(rows) {
            true => self.stop_at_call(name),
            false => Ok(self.unknown(name)),
        }
    }

    /// The rows that a filter leaves.
    fn picked(&mut self, rows: &Size, picks: Picks) -> Size {
        match picks {
            Picks::Part => rows.scaled(SOME),
            Picks::Same => self.part_of(rows),
        }
    }

    fn written_list(&mut self, all: Vec<Value>) -> Value {
        let list = self.cell(Is::List, Size::of(all.len() as f64), all.first().cloned());
        if let Value::Cell(cell) = list {
            self.cells[cell].fixed = Some(all);
        }
        list
    }

    /// Whether an axis is the columns. Nothing if nobody knows.
    fn axis(&self, axis: &Value) -> Option<bool> {
        match (axis, axis.literal(), axis.exact()) {
            (Value::None, ..) => Some(false),
            (_, Some("index" | "rows"), _) => Some(false),
            (_, Some("columns"), _) => Some(true),
            (_, _, Some(0.0)) => Some(false),
            (_, _, Some(number)) if number.abs() == 1.0 => Some(true),
            _ => None,
        }
    }

    /// What `apply` gives to the function of the user, after the value itself.
    fn with_others(&mut self, value: Value, given: &Given) -> Res<Given> {
        const OWN: &str = "func axis raw result_type engine engine_kwargs";
        let mut own = self.packed(given.named("args"), None)?;
        own.all.insert(0, value);
        let named = given.named.iter();
        let named = named.filter(|(name, _)| !has(OWN, name) && &**name != "args");
        own.named = named.cloned().collect();
        Ok(own)
    }

    /// A column out of what a function gave for each value.
    fn column_made(&mut self, column: Value, made: &Value) -> Value {
        let is_large = self.is_large(made);
        match column {
            Value::Series(one) => Value::Series(Rc::new(Series {
                keys: None,
                picks: Picks::Part,
                holds: match made {
                    _ if is_large => Holds::Groups,
                    Value::Cell(_) | Value::Tuple(_) => Holds::Lists,
                    _ => Holds::Values,
                },
                ..Series::clone(&one)
            })),
            other => other,
        }
    }

    /// A table with a column for each different value. Nobody knows how many those are.
    fn wide(&mut self, of: &Frame) -> Value {
        let made = Frame {
            rows: self.part_of(&of.rows),
            columns: self.part_of(&of.rows),
            keys: None,
            lists: Rc::default(),
            name: None,
            ..of.clone()
        };
        self.cells(&made, Kind::Compute, 5.0);
        table(made)
    }

    fn groups(&mut self, of: &Frame, is_column: bool, by: Option<Keys>) -> Value {
        let whole = self.symbols.amount(&of.rows);
        let is_few = !self.symbols.is_large(&whole);
        let sure = is_few.then(|| self.smaller(&whole, &Size::of(FEW)));
        let groups = self.symbols.add(SymbolIs::Groups { whole, sure });
        let members = self.symbols.add(SymbolIs::Members { groups });
        Value::Grouped(Rc::new(Grouped {
            frame: of.clone(),
            groups,
            members,
            by,
            is_column,
        }))
    }

    fn join_tables(&mut self, of: &Frame, name: &str, given: &Given) -> Res<Value> {
        let named = given.named("right").or(given.named("other"));
        let other = named.cloned().unwrap_or(Value::None);
        let other = self.finished(other)?;
        let other = match &other {
            Value::Frame(other) => Frame::clone(other),
            Value::Series(other) => Frame {
                keys: other.keys.clone(),
                holds: other.holds,
                ..frame(other.rows.clone(), Size::one(), other.name.clone())
            },
            _ => return self.stop_at_call(name),
        };
        let is_near = name.ends_with("asof");
        // `df.join` of pandas goes along the index.
        let is_index = of.pandas && name == "join";
        let how = match given.named("how") {
            None if is_index => "left",
            None => "inner",
            Some(how) => match how.literal() {
                Some(
                    how @ ("inner" | "left" | "right" | "outer" | "full" | "cross" | "semi"
                    | "anti" | "outer_coalesce"),
                ) => how,
                _ => return self.stop_at_call(name),
            },
        };
        let how = how.to_owned();
        let how = &how[..];
        let is_single = |keys: &Option<Keys>, by: Option<Vec<Rc<str>>>| match (keys, by) {
            (Some(keys), Some(by)) => keys.iter().all(|key| by.contains(key)),
            _ => false,
        };
        let by = |reader: &Self, side: &str| {
            let on = given.named("on").or(given.named(side));
            names_in(&reader.cells, on)
        };
        let has_index = |side: &str| given.is_true(side) || is_index;
        // The index is of those columns, or counts the rows.
        let right = has_index("right_index") && other.keys.is_some() && !other.is_loose;
        let right = right || is_single(&other.keys, by(self, "right_on"));
        let left = has_index("left_index")
            && of.keys.is_some()
            && !of.is_loose
            && given.named("on").is_none();
        let left = left || is_single(&of.keys, by(self, "left_on"));
        let (left, right) = match given.named("validate").map(Value::literal) {
            None => (left, right),
            Some(Some("1:1" | "one_to_one")) => (true, true),
            Some(Some("m:1" | "many_to_one")) => (left, true),
            Some(Some("1:m" | "one_to_many")) => (true, right),
            Some(Some("m:m" | "many_to_many")) => (left, right),
            Some(_) => return self.stop_at_call(name),
        };
        let both_rows = of.rows.plus(&other.rows);
        let is_outer = matches!(how, "outer" | "full" | "outer_coalesce");
        let rows = match how {
            _ if is_near => of.rows.clone(),
            "cross" => self.symbols.times(&of.rows, &other.rows),
            "semi" | "anti" => of.rows.scaled(SOME),
            _ if is_outer && (left || right) => both_rows.clone(),
            "left" | "inner" if right => of.rows.clone(),
            "right" | "inner" if left => other.rows.clone(),
            "left" | "right" if left || right => both_rows.clone(),
            // How often a row fits to the other side depends on what is in the columns.
            _ if !self.symbols.is_large(&other.rows) => of.rows.clone(),
            _ if !self.symbols.is_large(&of.rows) => other.rows.clone(),
            _ => {
                let whole = self.symbols.amount(&other.rows);
                let same = self.part_of(&whole);
                self.symbols.times(&of.rows, &same)
            }
        };
        self.charge(Kind::Match, &both_rows.scaled(40.0 * NS), of.name.clone());
        let is_semi = matches!(how, "semi" | "anti");
        self.spend(of.lists.len() + other.lists.len())?;
        let made = Frame {
            rows,
            columns: match is_semi {
                true => of.columns.clone(),
                false => of.columns.plus(&other.columns),
            },
            is_grouped: of.is_grouped && (is_semi || other.is_grouped),
            keys: of
                .keys
                .clone()
                .filter(|_| is_semi || is_near || right && matches!(how, "left" | "inner")),
            holds: of.holds.max(other.holds),
            lists: of.lists.iter().chain(other.lists.iter()).cloned().collect(),
            name: of.name.clone().filter(|_| is_semi || is_near || right),
            ..of.clone()
        };
        self.cells(&made, Kind::Match, if of.pandas { 5.0 } else { 2.0 });
        if how == "cross"
            && let Some(last) = self.charges.last_mut()
        {
            last.pairs = Some((of.rows.clone(), other.rows.clone()));
        }
        Ok(table(made))
    }

    /// Functions of the user that get a whole column, also in a list or a dict. Whether
    /// one of them gives something as long as that.
    fn run_functions(&mut self, value: &Value, turns: &Size, item: &Value) -> Res<bool> {
        let all = match value {
            value if value.is_function() => {
                let gathers = "builtins.list builtins.set builtins.tuple builtins.sorted \
                    builtins.frozenset";
                if matches!(value, Value::Known(path) if has(gathers, path)) {
                    return Ok(true);
                }
                let made = self.each_call(turns, None, value, &Given::of(item.clone()))?;
                return Ok(self.is_large(&made));
            }
            // All different values.
            Value::Text(_, Some(text)) => return Ok(&**text == "unique"),
            Value::Tuple(all) => all.to_vec(),
            Value::Cell(cell) => {
                let found = &self.cells[*cell];
                let mut all: Vec<Value> = found.fixed.clone().unwrap_or_default();
                all.extend(found.fields.values().cloned());
                all.extend(found.item.clone().filter(|_| found.fixed.is_none()));
                all
            }
            _ => return Ok(false),
        };
        let mut is_long = false;
        for one in all {
            if !matches!((&one, value), (Value::Cell(a), Value::Cell(b)) if a == b) {
                is_long |= self.run_functions(&one, turns, item)?;
            }
        }
        Ok(is_long)
    }

    /// `rolling(7)`, where the window has to stay the same when there is more data.
    fn check_window(&mut self, given: &Given) -> Res<()> {
        for value in given.every().cloned().collect::<Vec<_>>() {
            if let Value::Number(number) = &value
                && self.symbols.is_large(&number.size)
            {
                return self.stop(Why::Number);
            }
        }
        Ok(())
    }

    fn window(&mut self, name: &str, rows: &Size, given: &Given) -> Res<()> {
        if name.ends_with("apply")
            && let Some(function) = given.all.first().cloned()
        {
            if name.starts_with("expanding") {
                return self.stop_at_call("apply");
            }
            let item = series(Size::of(FEW), true, None);
            self.each_call(rows, None, &function, &Given::of(item))?;
        }
        Ok(())
    }

    fn call_on_series(&mut self, of: &Series, name: &str, given: &Given) -> Res<Value> {
        let is_safe = "explode list.len str.len to_frame reset_index head filter len list.sum \
            list.mean list.max list.min list.n_unique list.eval list.first list.last";
        if of.holds == Holds::Groups && !has(is_safe, name) {
            return self.stop(Why::Different);
        }
        // Each list is put behind the ones before it, and all of that is copied.
        if of.holds != Holds::Values && matches!(name, "sum" | "cumsum" | "cum_sum") {
            return self.stop_at_call(name);
        }
        let value = self.on_series(of, name, given)?;
        let Value::Series(made) = value else {
            return Ok(value);
        };
        let gives_lists = "str.split str.rsplit str.findall str.extract_all str.split_exact";
        let is_same = "head tail limit filter sort sort_values sample dropna drop_nulls fillna \
            slice copy reset_index alias rename astype cast unique drop_duplicates apply map \
            map_elements list.eval";
        let holds = match name {
            _ if has(gives_lists, name) => Holds::Lists,
            "apply" | "map" | "map_elements" | "transform" => made.holds,
            _ if has(is_same, name) => of.holds,
            _ => Holds::Values,
        };
        Ok(Value::Series(Rc::new(Series {
            holds,
            keys: None,
            ..Series::clone(&made)
        })))
    }

    fn on_series(&mut self, of: &Series, name: &str, given: &Given) -> Res<Value> {
        let first = given.all.first().cloned();
        let rows = of.rows.clone();
        let over = of.name.clone();
        let with_rows = |rows: Size| series(rows, of.pandas, of.name.clone());
        let same = || Value::Series(Rc::new(of.clone()));
        let speed = if of.pandas { 4.0 } else { 1.5 };
        if let Some((part, rest)) = name.split_once('.') {
            return Ok(match part {
                "plot" => {
                    self.draw(
                        &rows,
                        if rest.contains("bar") {
                            50_000.0
                        } else {
                            100.0
                        },
                    );
                    Value::object("matplotlib")
                }
                _ if has(WINDOWS, part) => {
                    self.window(name, &rows, given)?;
                    if let (Some(value), true) = (&first, rest.starts_with("agg"))
                        && self.has_function(value, 0)
                    {
                        return self.stop_at_call(rest);
                    }
                    self.charge(Kind::Compute, &rows.scaled(20.0 * NS), over);
                    same()
                }
                "str" | "cat" if rest == "get_dummies" => return self.stop_at_call(rest),
                "str" if rest == "cat" && first.is_none() => {
                    self.charge(Kind::Compute, &rows.scaled(30.0 * NS), over);
                    Value::Text(rows.scaled(FEW), None)
                }
                _ if has(PARTS, part) => {
                    let each = if part == "str" { 80.0 } else { 10.0 };
                    if let Some(function) = first
                        && self.has_function(&function, 0)
                    {
                        return self.stop_at_call(rest);
                    }
                    self.charge(Kind::Compute, &rows.scaled(each * NS), over);
                    same()
                }
                _ => return self.unless_small(&rows, rest, given),
            });
        }
        Ok(match name {
            "apply" | "map" | "map_elements" | "transform" | "agg" | "aggregate" => {
                let function = first.unwrap_or(Value::None);
                let is_agg = name.starts_with("agg");
                if !is_agg && function.is_function() {
                    self.charge(Kind::Loops, &rows.scaled(150.0 * NS), over.clone());
                    let one = self.with_others(Value::VALUE, given)?;
                    let made = self.each_call(&rows, over, &function, &one)?;
                    return Ok(self.column_made(same(), &made));
                }
                let is_long = self.run_functions(&function, &Size::one(), &same())?;
                self.charge(Kind::Compute, &rows.scaled(30.0 * NS), over);
                match is_agg {
                    true if is_long => return self.stop_at_call(name),
                    true => Value::VALUE,
                    false => same(),
                }
            }
            "to_list" | "tolist" | "to_pylist" => {
                self.charge(Kind::Loops, &rows.scaled(20.0 * NS), over.clone());
                self.list(rows, Value::VALUE, over)
            }
            "to_numpy" | "to_array" => Value::Array([rows].into()),
            "to_dict" => {
                self.charge(Kind::Loops, &rows.scaled(60.0 * NS), over.clone());
                let made = self.cell(Is::Dict, rows, Some(Value::VALUE));
                if let Value::Cell(cell) = made {
                    self.cells[cell].name = over;
                    self.cells[cell].key = Some(Value::VALUE);
                }
                made
            }
            "items" | "iteritems" => {
                self.charge(Kind::Loops, &rows.scaled(60.0 * NS), over.clone());
                let pair = Value::Tuple([Value::VALUE, Value::VALUE].into());
                Value::items(rows, pair, over)
            }
            "filter" => {
                self.charge(Kind::Compute, &rows.scaled(speed * NS), over);
                let picks = match &first {
                    Some(Value::Series(one)) => one.picks,
                    _ => Picks::Part,
                };
                with_rows(self.picked(&rows, picks))
            }
            "value_counts" => {
                self.charge(Kind::Group, &rows.scaled(40.0 * NS), over);
                let rows = self.part_of(&rows);
                match of.pandas {
                    true => series(rows, true, None),
                    false => table(frame(rows, Size::of(2.0), None)),
                }
            }
            "groupby" | "resample" => {
                self.charge(Kind::Group, &rows.scaled(40.0 * NS), over.clone());
                let own = Frame {
                    pandas: true,
                    ..frame(rows, Size::one(), over)
                };
                let by = given.named("by").cloned().unwrap_or(Value::None);
                if self.has_function(&by, 0) {
                    self.each_call(&own.rows, None, &by, &Given::of(Value::VALUE))?;
                }
                self.groups(&own, true, None)
            }
            "to_frame" | "reset_index" => {
                let columns = if name == "to_frame" { 1.0 } else { 2.0 };
                table(Frame {
                    keys: of.keys.clone(),
                    holds: of.holds,
                    ..frame(rows, Size::of(columns), over).with_kind(of.pandas)
                })
            }
            "explode" if of.holds == Holds::Groups => {
                match rows.terms().next().and_then(|(term, _)| term.only()) {
                    Some((symbol, 1)) => with_rows(self.symbols.whole(symbol)),
                    _ => return self.stop(Why::Different),
                }
            }
            "explode" => with_rows(rows.scaled(FEW)),
            "append" | "extend" => {
                let list = self.written_list(vec![same(), first.unwrap_or(Value::None)]);
                match self.concat(&list, of.pandas, &Given::default())? {
                    Value::Frame(all) => series(all.rows.clone(), of.pandas, None),
                    other => other,
                }
            }
            "plot" | "hist" => {
                self.draw(&rows, 100.0);
                Value::object("matplotlib")
            }
            "corr" | "cov" | "dot" | "equals" => {
                self.charge(Kind::Compute, &rows.scaled(10.0 * NS), over);
                Value::VALUE
            }
            "get" | "searchsorted" | "item" => Value::VALUE,
            "describe" => {
                self.charge(Kind::Compute, &rows.scaled(50.0 * NS), over);
                with_rows(Size::of(9.0))
            }
            "quantile" | "median" => {
                self.charge(Kind::Compute, &rows.scaled(15.0 * NS), over);
                Value::VALUE
            }
            "iter_slices" | "rolling_map" | "rolling_apply" => return self.stop_at_call(name),
            _ if has(WINDOWS, name) => {
                self.check_window(given)?;
                method(&same(), name)
            }
            _ if name.starts_with("rolling_") => {
                self.check_window(given)?;
                self.charge(Kind::Compute, &rows.scaled(20.0 * NS), over);
                same()
            }
            _ if has(FIRST, name) => {
                let named = ["n", "k", "length"];
                let count = named.iter().find_map(|name| given.named(name)).cloned();
                let share = given.named("frac").or(given.named("fraction")).cloned();
                let rows = match (count, share.filter(|one| !matches!(one, Value::None))) {
                    (_, Some(share)) => match share.exact() {
                        Some(share) => rows.scaled(share),
                        None => self.part_of(&rows),
                    },
                    (Some(Value::None), None) => match name {
                        "sample" => Size::one(),
                        _ => rows,
                    },
                    (Some(count), None) => {
                        let count = self.as_number(&count);
                        match count.number() {
                            Some(count) if count < 0.0 => rows,
                            _ => self.smaller(&self.symbols.amount(&count), &rows),
                        }
                    }
                    (None, None) if name == "slice" => rows,
                    (None, None) => Size::of(5.0),
                };
                if !matches!(name, "head" | "tail" | "limit") {
                    self.charge(Kind::Compute, &of.rows.scaled(20.0 * NS), over);
                }
                with_rows(rows)
            }
            _ if has(SORTS, name) => {
                self.sort(&rows, 8.0, over);
                same()
            }
            _ if has(EACH_ROW, name) => {
                // `isin` and the like go through what they get too.
                self.through(given, 10.0, Kind::Compute);
                self.charge(Kind::Compute, &rows.scaled(speed * NS), over);
                let mut made = of.clone();
                made.picks = Picks::Part;
                Value::Series(Rc::new(made))
            }
            _ if has(FEWER, name) => {
                self.charge(Kind::Compute, &rows.scaled(speed * NS), over);
                with_rows(rows.scaled(0.9))
            }
            _ if has(DIFFERENT, name) => {
                self.charge(Kind::Group, &rows.scaled(30.0 * NS), over);
                with_rows(self.part_of(&rows))
            }
            _ if has(ONE, name) => {
                self.charge(Kind::Compute, &rows.scaled(speed * NS), over);
                match name {
                    "count" | "len" => Value::number(rows),
                    "nunique" | "n_unique" => Value::number(self.part_of(&rows)),
                    _ => Value::VALUE,
                }
            }
            _ if has(WRITES, name) => {
                self.charge(Kind::Save, &rows.scaled(100.0 * NS), over);
                Value::None
            }
            _ if has(ABOUT, name) => Value::VALUE,
            _ => return self.unless_small(&rows, name, given),
        })
    }

    fn call_on_groups(&mut self, of: &Grouped, name: &str, given: &Given) -> Res<Value> {
        let groups = Size::symbol(of.groups);
        let first = given.all.first().cloned();
        let over = of.frame.name.clone();
        let rows = of.frame.rows.clone();
        let whole = match of.is_column {
            true => series(rows.clone(), of.frame.pandas, over.clone()),
            false => table(of.frame.clone()),
        };
        let part = group(of);
        let count = match of.is_column {
            true => Size::one(),
            false => of.frame.columns.clone(),
        };
        let holding = |columns: Size, holds: Holds| match of.is_column {
            true => Value::Series(Rc::new(Series {
                rows: groups.clone(),
                pandas: of.frame.pandas,
                name: None,
                keys: of.by.clone(),
                holds,
                picks: Picks::Part,
            })),
            false => table(Frame {
                rows: groups.clone(),
                columns,
                is_grouped: true,
                name: None,
                keys: of.by.clone(),
                holds,
                lists: Rc::default(),
                is_loose: false,
                grows_at: None,
                ..of.frame.clone()
            }),
        };
        let one_each = |columns: Size| holding(columns, Holds::Values);
        if of.frame.holds == Holds::Groups {
            return self.stop(Why::Different);
        }
        let columns = series(Size::symbol(of.members), of.frame.pandas, None);
        let cells = self.symbols.times(&rows, &count);
        Ok(match name {
            "agg" | "aggregate" => {
                let mut all = Vec::new();
                let mut is_long = false;
                for value in given.every().cloned().collect::<Vec<_>>() {
                    if of.frame.pandas {
                        is_long |= self.run_functions(&value, &groups, &columns)?;
                        all.push(plain());
                    } else {
                        all.extend(self.expressions(&value)?);
                    }
                }
                // Without `sum()` or the like, the values of a group become a list.
                is_long |= !of.frame.pandas && all.iter().any(|one| !one.is_one);
                let places = Some((of.groups, of.members));
                self.run_expressions(&all, &rows, places, &over)?;
                self.charge(Kind::Group, &rows.scaled(10.0 * NS), over);
                let holds = if is_long {
                    Holds::Groups
                } else {
                    Holds::Values
                };
                holding(Size::of(all.len().max(1) as f64 + 1.0), holds)
            }
            "pipe" => {
                let own = Value::Grouped(Rc::new(of.clone()));
                self.call(&first.unwrap_or(Value::None), given.skip(1).after(own))?
            }
            "apply" | "map_groups" => {
                let Some(function) = first else {
                    return self.stop_at_call(name);
                };
                let item = given.skip(1).after(part);
                // Cutting a group out of a table takes a while.
                self.charge(Kind::Group, &groups.scaled(1e5 * NS), over.clone());
                let made = self.each_call(&groups, over, &function, &item)?;
                match &made {
                    Value::Frame(made) => {
                        let rows = self.symbols.times(&groups, &made.rows);
                        table(Frame {
                            rows: self.symbols.amount(&rows),
                            name: None,
                            is_grouped: false,
                            waits: None,
                            ..Frame::clone(made)
                        })
                    }
                    made if self.is_large(made) => holding(Size::of(2.0), Holds::Groups),
                    _ => one_each(Size::of(2.0)),
                }
            }
            "transform" | "filter" => {
                let function = first.unwrap_or(Value::None);
                self.charge(Kind::Group, &cells.scaled(20.0 * NS), over);
                let item = if name == "filter" { part } else { columns };
                self.run_functions(&function, &groups, &item)?;
                match (name, &whole) {
                    ("filter", Value::Frame(whole)) => table(Frame {
                        rows: self.part_of(&rows),
                        ..Frame::clone(whole)
                    }),
                    _ => whole,
                }
            }
            "get_group" => part,
            "size" | "count" | "len" | "ngroup" | "cumcount" | "nunique" | "n_unique" => {
                self.charge(Kind::Group, &rows.scaled(15.0 * NS), over.clone());
                match name {
                    "ngroup" | "cumcount" => series(rows, true, over),
                    "size" => series(groups, true, None),
                    _ => one_each(Size::of(2.0)),
                }
            }
            "head" | "tail" | "sample" => {
                self.charge(Kind::Group, &rows.scaled(15.0 * NS), over);
                let rows = self.part_of(&rows);
                self.with_size(&whole, &rows)
            }
            "nth" | "value_counts" | "describe" | "rank" | "ohlc" | "nlargest" | "nsmallest" => {
                self.sort(&rows, 10.0, over);
                match name {
                    "rank" => whole,
                    "describe" | "ohlc" => one_each(count),
                    _ => {
                        let rows = self.part_of(&rows);
                        self.with_size(&whole, &rows)
                    }
                }
            }
            _ if has(WINDOWS, name) => {
                self.check_window(given)?;
                method(&whole, name)
            }
            "all" if !of.frame.pandas => {
                self.charge(Kind::Group, &cells.scaled(10.0 * NS), over);
                holding(count, Holds::Groups)
            }
            _ if has(ONE, name) || name == "all" => {
                self.charge(Kind::Group, &cells.scaled(10.0 * NS), over);
                one_each(count)
            }
            _ if has(EACH_ROW, name) => {
                self.charge(Kind::Group, &cells.scaled(15.0 * NS), over);
                whole
            }
            _ => return self.unless_small(&rows, name, given),
        })
    }

    fn call_on_expression(&mut self, of: &Expression, name: &str, given: &Given) -> Res<Value> {
        let mut made = of.clone();
        let is_function = |value: &Value| value.is_function() && value.literal().is_none();
        let own_name = of.name.clone();
        let mut functions = Vec::new();
        for value in given.every().cloned().collect::<Vec<_>>() {
            if is_function(&value)
                && !matches!(&value, Value::Known(path) if path.starts_with("polars."))
            {
                functions.push(value);
                continue;
            }
            for one in self.expressions(&value)? {
                let is_one = made.is_one;
                made = both(&made, &one);
                made.is_one = is_one;
            }
            // `is_in(names)` goes through that too.
            if self.is_large(&value) {
                self.through(&Given::of(value), 10.0, Kind::Compute);
            }
        }
        let (part, last) = name.split_once('.').unwrap_or(("", name));
        match last {
            "map_elements" | "apply" | "rolling_map" if functions.len() == 1 => {
                made.calls.push((functions.remove(0), true));
            }
            "map_batches" if functions.len() == 1 => {
                made.calls.push((functions.remove(0), false));
            }
            "pipe" if functions.len() == 1 => {
                let given = given.skip(1).after(Value::Expr(Rc::new(of.clone())));
                return self.call(&functions.remove(0), given);
            }
            _ if !functions.is_empty() => return self.stop_at_call(last),
            _ => {}
        }
        match last {
            _ if has(PARTS, part) => made.each += if part == "str" { 40.0 } else { 5.0 },
            "over" => {
                made.each += 40.0;
                made.is_one = false;
            }
            "then" | "otherwise" | "when" | "map_elements" | "apply" | "map_batches" | "filter"
            | "alias" | "explode" | "flatten" | "exclude" | "keep_name" | "get" | "gather"
            | "slice" | "head" | "tail" | "limit" | "append" | "inspect" | "reshape" | "rle"
            | "rolling_map" | "search_sorted" | "is_close" | "as_struct" | "dt" => made.each += 2.0,
            "unique" | "value_counts" | "drop_duplicates" => made.each += 30.0,
            "n_unique" | "median" | "quantile" | "nunique" => {
                made.each += 30.0;
                made.is_one = true;
            }
            "sort" | "sort_by" | "rank" | "arg_sort" | "top_k" | "bottom_k" | "mode" | "cut"
            | "qcut" => made.sorts |= last != "cut",
            _ if last.starts_with("rolling_") => {
                self.check_window(given)?;
                made.each += 20.0;
            }
            _ if has(ONE, last) => {
                made.each += 2.0;
                made.is_one = true;
            }
            _ if has(EACH_ROW, last) || has(FEWER, last) => made.each += 2.0,
            _ => return self.stop_at_call(last),
        }
        made.name = match last {
            "alias" => given.all.first().and_then(Value::literal).map(Rc::from),
            _ => own_name,
        };
        made.count = if last == "alias" { 1.0 } else { of.count };
        if matches!(
            last,
            "not_" | "is_in" | "is_null" | "is_not_null" | "is_between"
        ) {
            made.picks = Picks::Part;
        }
        if last == "eq"
            && given.all.first().is_some_and(|one| {
                !matches!(one, Value::Expr(_)) && one.literal().is_none() && one.exact().is_none()
            })
        {
            made.picks = Picks::Same;
        }
        Ok(Value::Expr(Rc::new(made)))
    }

    // `df["price"]`, `df.price` and `df.loc[…]`

    pub fn table_item(&mut self, of: &Value, _at: &Expr, key: &Value) -> Res<Value> {
        let of = self.finished(of.clone())?;
        Ok(match &of {
            Value::Method(place) => {
                let (inner, name) = &**place;
                match &**name {
                    "loc" | "iloc" | "at" | "iat" => {
                        self.located(inner, key, matches!(&**name, "loc" | "at"))?
                    }
                    // `df.groupby("a").rolling(7)["x"]`, `s.str[0]`
                    _ => match inner {
                        Value::Series(_) => {
                            let rows = self.size(inner).unwrap_or_else(Size::one);
                            self.charge(Kind::Compute, &rows.scaled(50.0 * NS), None);
                            inner.clone()
                        }
                        _ => of.clone(),
                    },
                }
            }
            Value::Grouped(grouped) => {
                let is_column = !matches!(key, Value::Cell(_) | Value::Tuple(_));
                Value::Grouped(Rc::new(Grouped {
                    frame: Frame {
                        columns: match key {
                            Value::Cell(cell) => self.size_of_cell(*cell),
                            Value::Tuple(all) => Size::of(all.len() as f64),
                            _ => Size::one(),
                        },
                        ..grouped.frame.clone()
                    },
                    is_column,
                    ..Grouped::clone(grouped)
                }))
            }
            Value::Series(one) => match key {
                Value::Series(_) | Value::Array(_) | Value::Cell(_) => {
                    self.masked(&of, &one.rows.clone(), &Size::one(), key)?
                }
                _ => Value::VALUE,
            },
            Value::Frame(one) => match key {
                Value::Series(_) | Value::Array(_) => {
                    self.masked(&of, &one.rows.clone(), &one.columns.clone(), key)?
                }
                Value::Frame(_) => of.clone(),
                Value::Cell(cell) => {
                    let names = self.size_of_cell(*cell);
                    match self.symbols.is_large(&names) {
                        true => self.masked(&of, &one.rows.clone(), &one.columns.clone(), key)?,
                        false => {
                            let made = Frame {
                                columns: names,
                                ..Frame::clone(one)
                            };
                            self.cells(&made, Kind::Compute, 0.5);
                            table(made)
                        }
                    }
                }
                Value::Tuple(_) if !one.pandas => self.located(&of, key, false)?,
                Value::Number(_) if !one.pandas => table(Frame {
                    rows: Size::one(),
                    ..Frame::clone(one)
                }),
                _ => column_of(one, key.literal()),
            },
            _ => Value::VALUE,
        })
    }

    /// The rows of something for which a column of yes and no says yes, or that are in a
    /// list of places.
    fn masked(&mut self, of: &Value, rows: &Size, columns: &Size, key: &Value) -> Res<Value> {
        let all = self.symbols.times(rows, columns);
        let name = match of {
            Value::Frame(frame) => frame.name.clone(),
            Value::Series(series) => series.name.clone(),
            _ => None,
        };
        self.charge(Kind::Compute, &all.scaled(3.0 * NS), name);
        let size = match key {
            Value::Series(mask) => self.picked(rows, mask.picks),
            key => {
                let own = self.size(key).unwrap_or_else(Size::one);
                match own == *rows {
                    true => rows.scaled(SOME),
                    false => own,
                }
            }
        };
        Ok(self.with_size(of, &size))
    }

    /// `df.loc[rows, columns]`
    fn located(&mut self, of: &Value, key: &Value, is_label: bool) -> Res<Value> {
        let (row, names) = match key {
            Value::Tuple(parts) if parts.len() == 2 => (parts[0].clone(), Some(parts[1].clone())),
            key => (key.clone(), None),
        };
        self.work(1_000.0 * NS);
        let is_one = matches!(
            row,
            Value::Small(_) | Value::Number(_) | Value::Text(..) | Value::Tuple(_)
        );
        // With the same thing several times in the index, this gives all of those rows.
        if let Value::Frame(one) = of
            && one.is_loose
            && is_label
            && is_one
        {
            let rows = self.part_of(&one.rows);
            self.charge(Kind::Compute, &rows.scaled(3.0 * NS), one.name.clone());
            let part = table(Frame {
                rows,
                name: None,
                ..Frame::clone(one)
            });
            return Ok(match &names {
                Some(Value::Text(..)) => self.table_item(
                    &part,
                    &super::calls::nothing(),
                    &names.unwrap_or(Value::None),
                )?,
                _ => part,
            });
        }
        let of = match (of, &names) {
            (Value::Frame(_), None) if is_one => return Ok(Value::ROW),
            (Value::Series(_), _) if is_one => return Ok(Value::VALUE),
            (Value::Frame(one), Some(name)) => match name {
                // All columns.
                Value::None | Value::Slice(_) => of.clone(),
                Value::Cell(cell) => table(Frame {
                    columns: self.size_of_cell(*cell),
                    ..Frame::clone(one)
                }),
                _ if is_one => return Ok(Value::VALUE),
                _ => column(one),
            },
            _ => of.clone(),
        };
        if is_one {
            return Ok(Value::ROW);
        }
        match (&row, &of) {
            (Value::None, _) => Ok(of),
            (Value::Slice(parts), _) => {
                let whole = self.size(&of).unwrap_or_else(Size::one);
                let size = self.length(&whole, parts);
                Ok(self.with_size(&of, &size))
            }
            (_, Value::Frame(one)) => {
                self.masked(&of, &one.rows.clone(), &one.columns.clone(), &row)
            }
            (_, Value::Series(one)) => self.masked(&of, &one.rows.clone(), &Size::one(), &row),
            _ => Ok(Value::VALUE),
        }
    }

    pub fn table_member(&mut self, of: &Value, name: &str) -> Value {
        let (rows, columns, is_pandas, over) = match of {
            Value::Frame(one) => (
                one.rows.clone(),
                Some(one.columns.clone()),
                one.pandas,
                one.name.clone(),
            ),
            Value::Series(one) => (one.rows.clone(), None, one.pandas, one.name.clone()),
            _ => return method(of, name),
        };
        let number = |size: &Size| Value::number(size.clone());
        let known = [
            EACH_ROW, FEWER, DIFFERENT, FIRST, ONE, SORTS, WRITES, ABOUT, WINDOWS, PARTS,
        ];
        match (name, columns) {
            ("shape", Some(columns)) => {
                Value::Tuple([Value::count_of(rows.clone()), number(&columns)].into())
            }
            ("shape", None) => Value::Tuple([number(&rows)].into()),
            ("height" | "num_rows", _) => Value::count_of(rows.clone()),
            ("size", None) => number(&rows),
            ("size", Some(columns)) => Value::number(self.symbols.times(&rows, &columns)),
            ("width" | "num_columns", Some(columns)) => number(&columns),
            ("columns" | "column_names", Some(columns)) => self.list(columns, Value::text(), None),
            ("dtypes" | "schema", Some(columns)) => {
                let made = self.cell(Is::Dict, columns, Some(Value::VALUE));
                if let Value::Cell(cell) = made {
                    self.cells[cell].key = Some(Value::text());
                }
                made
            }
            ("values", Some(columns)) => Value::Array([rows, columns].into()),
            ("values" | "array", None) => Value::Array([rows].into()),
            ("index", _) if is_pandas => series(rows, true, over),
            ("str" | "list", None) if matches!(of, Value::Series(one) if one.holds == Holds::Groups) => {
                method(of, name)
            }
            ("T", Some(columns)) => match of {
                Value::Frame(one) => table(Frame {
                    rows: columns,
                    columns: rows,
                    ..Frame::clone(one)
                }),
                _ => of.clone(),
            },
            ("empty", _) => Value::Bool(None),
            ("dtype" | "name" | "flags" | "attrs" | "ndim" | "hasnans", None) => Value::VALUE,
            ("is_unique" | "is_monotonic_increasing", _) => Value::Bool(None),
            // A column by its name.
            (name, Some(_)) if is_pandas && !known.iter().any(|list| has(list, name)) => {
                let is_method = "loc iloc at iat apply map applymap groupby merge join iterrows \
                    itertuples to_dict to_numpy to_records query filter head pivot pivot_table melt \
                    stack unstack explode value_counts describe plot hist boxplot agg aggregate \
                    transform pipe items sample corr cov resample transpose pop get append \
                    collect style to_pylist to_pydict column to_batches asfreq";
                match has(is_method, name) {
                    true => method(of, name),
                    false => match of {
                        Value::Frame(one) => column_of(one, Some(name)),
                        _ => series(rows, true, over),
                    },
                }
            }
            _ => method(of, name),
        }
    }
}

impl Frame {
    fn with_kind(self, pandas: bool) -> Self {
        Self { pandas, ..self }
    }
}

/// What a lazy table does now is only written down.
fn later(value: Value, waits: &Rc<Vec<Charge>>, charges: Vec<Charge>) -> Value {
    let all = || {
        let all = waits.iter().chain(&charges).cloned();
        Some(Rc::new(all.collect::<Vec<_>>()))
    };
    match value {
        Value::Frame(frame) => table(Frame {
            waits: all(),
            ..Frame::clone(&frame)
        }),
        Value::Grouped(grouped) => Value::Grouped(Rc::new(Grouped {
            frame: Frame {
                waits: all(),
                ..grouped.frame.clone()
            },
            ..Grouped::clone(&grouped)
        })),
        other => other,
    }
}
