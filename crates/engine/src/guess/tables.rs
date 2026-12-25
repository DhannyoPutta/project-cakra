//! What Polars, pandas and PyArrow do with tables and columns.
//!
//! The lists hold the names of methods that behave alike. A method that is in none of
//! them is unknown.

use std::rc::Rc;

use super::Why;
use super::builtin::{FEW, has, series};
use super::calls::method;
use super::size::{Is as SymbolIs, SOME, Size, Symbol};
use super::tree::Expr;
use super::value::{Charge, Expression, Frame, Given, Grouped, Is, Name, Picks, Series, Value};
use super::walk::{NS, Reader, Res, both};
use crate::complexity::Kind;

/// They make one row out of each, or one value.
const EACH_ROW: &str = "with_columns with_columns_seq select select_seq drop rename cast fill_null \
    fillna fill_nan assign astype reset_index set_index copy clone lazy to_pandas to_polars \
    replace replace_strict round abs clip shift diff cumsum cumprod cummax cummin cum_sum \
    cum_prod cum_max cum_min cum_count ffill bfill forward_fill backward_fill interpolate isna \
    notna isnull notnull is_null is_not_null is_nan is_not_nan is_finite is_infinite isin is_in \
    where mask to_frame select_dtypes infer_objects convert_dtypes add sub mul div truediv \
    floordiv mod pow radd rsub rmul rdiv with_row_index with_row_count hstack insert rechunk \
    shrink_to_fit shrink_dtype set_axis add_prefix add_suffix pct_change between is_between \
    is_duplicated is_unique duplicated is_first_distinct is_last_distinct alias eq ne lt le gt \
    ge neg not_ and_ or_ xor sqrt cbrt exp log log10 log1p sin cos tan arcsin arccos arctan \
    sinh cosh tanh sign floor ceil degrees radians hash reverse reindex \
    to_physical set_sorted first_valid_index truncate tz_localize tz_convert to_period \
    to_timestamp cut factorize combine_first update rle_id ewm_mean ewm_std ewm_var peak_max \
    peak_min to_datetime to_numeric to_timedelta drop_columns select_columns rename_columns \
    append_column combine_chunks add_column set_column cache set_flags droplevel swaplevel \
    rename_axis itercols set_names strip_schema_metadata replace_schema_metadata eval \
    is_not_nan gather_every fill_missing repeat_by lower_bound upper_bound \
    extend_constant map_columns with_name array_repeat";

/// The same, but giving fewer rows.
const FEWER: &str = "dropna drop_nulls drop_nans drop_null remove";

const DIFFERENT: &str = "unique drop_duplicates";

const FIRST: &str = "head tail limit sample nlargest nsmallest top_k bottom_k slice \
    fetch";

/// They give one value for a column.
const ONE: &str = "sum mean min max median std var count nunique n_unique null_count quantile any \
    all first last idxmax idxmin prod product skew kurt kurtosis sem mad arg_max arg_min argmax \
    argmin len item approx_n_unique nan_max nan_min get_loc dot corr cov autocorr entropy \
    is_empty bitwise_and bitwise_or bitwise_xor has_nulls product describe implode \
    max_by min_by";

const SORTS: &str = "sort sort_values sort_index sort_by rank argsort arg_sort mode set_index_sorted \
    qcut rolling_median rolling_quantile";

const WRITES: &str = "write_csv to_csv write_parquet to_parquet write_json to_json write_ndjson \
    write_excel to_excel to_string to_html to_markdown to_latex write_ipc write_ipc_stream \
    to_feather to_pickle to_hdf write_avro write_table write_delta glimpse write_clipboard \
    sink_csv sink_parquet sink_ipc sink_ndjson to_orc to_stata";

/// What they are about has nothing to do with the rows.
const ABOUT: &str = "info memory_usage estimated_size explain collect_schema equals frame_equal \
    get_column_index n_chunks show_graph num_rows num_columns nbytes __len__ \
    flags";

/// Behind these, a column has functions of one kind.
const PARTS: &str = "str dt cat list struct arr bin name array ext";

const WINDOWS: &str = "rolling expanding ewm";

/// The functions of Polars that are about columns.
const COLUMNS: &str = "col lit all exclude nth element concat_str concat_list format struct when \
    coalesce max_horizontal min_horizontal sum_horizontal mean_horizontal any_horizontal \
    all_horizontal cum_sum_horizontal date datetime duration time from_epoch arctan2 field \
    row_index reduce fold int_range arange int_ranges date_range datetime_range cum_count \
    cum_sum corr cov rolling_corr rolling_cov map_batches map_groups arg_where \
    business_day_count linear_space ones zeros repeat first last len count sum \
    mean min max median std var n_unique implode quantile approx_n_unique concat_arr head tail";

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
        waits: None,
    }
}

pub(super) fn column(frame: &Frame) -> Value {
    series(frame.rows.clone(), frame.pandas, frame.name.clone())
}

fn table(frame: Frame) -> Value {
    Value::Frame(Rc::new(frame))
}

/// The rows of one group.
pub(super) fn group(grouped: &Grouped) -> Value {
    let rows = Size::symbol(grouped.members);
    match grouped.is_column {
        true => series(rows, grouped.frame.pandas, None),
        false => table(Frame {
            rows,
            name: None,
            waits: None,
            ..grouped.frame.clone()
        }),
    }
}

/// A plain column, by its name.
fn plain() -> Expression {
    Expression {
        each: 0.0,
        sorts: false,
        is_one: false,
        picks: Picks::Part,
        calls: Vec::new(),
    }
}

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
        // `pl.DataFrame.from_dicts` and the like.
        let name = name.strip_prefix("DataFrame.").unwrap_or(name);
        let name = name.strip_prefix("Table.").unwrap_or(name);
        let name = name.strip_prefix("csv.").unwrap_or(name);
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
                let data = given.get(0, "data").cloned().unwrap_or(Value::None);
                let mut frame = self.make_table(&data, given)?;
                frame.pandas = is_pandas;
                frame.waits = (name == "LazyFrame").then(Rc::default);
                table(frame)
            }
            "Series" | "Index" | "array" | "Categorical" | "DatetimeIndex" | "chunked_array" => {
                // `pl.Series("name", values)`
                let place = usize::from(first.literal().is_some());
                let data = given.get(place, "values").or(given.named("data"));
                let data = data.cloned().unwrap_or(Value::None);
                let (size, _, over) = match &data {
                    Value::None => (Size::default(), Value::None, None),
                    data => self.all_of(data)?,
                };
                self.charge(Kind::Compute, &size.scaled(30.0 * NS), over.clone());
                series(size, is_pandas, over)
            }
            "concat" | "concat_tables" => self.concat(&first, is_pandas, given)?,
            "union" => return self.stop_at_call(name),
            "merge" | "merge_asof" | "merge_ordered" => {
                let given = Given {
                    all: given.all.iter().skip(1).cloned().collect(),
                    ..given.clone()
                };
                self.call_method(&first, name, &given)?
            }
            "to_datetime" | "to_numeric" | "to_timedelta" | "isna" | "isnull" | "notna"
            | "notnull" | "cut" | "qcut" | "unique" | "factorize" | "value_counts"
            | "pivot_table" | "melt" | "pivot" => {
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
                if name == "factorize" {
                    return Ok(Value::Tuple([of.clone(), of].into()));
                }
                let given = Given {
                    all: given.all.iter().skip(1).cloned().collect(),
                    ..given.clone()
                };
                self.call_method(&of, name, &given)?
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
                let rows = self.part_of(&rows);
                table(Frame {
                    pandas: true,
                    is_grouped: true,
                    ..frame(rows, Size::of(FEW), None)
                })
            }
            "date_range" | "bdate_range" | "period_range" | "timedelta_range"
            | "datetime_range" | "int_range" | "arange" => {
                let size = match (given.named("periods"), name) {
                    (Some(count), _) => self.as_number(&count.clone()),
                    (_, "int_range" | "arange") => {
                        let range = self.call_builtin("range", given)?;
                        self.size(&range).unwrap_or_else(Size::one)
                    }
                    // From one date to another, both written in the code.
                    _ if given.every().all(|one| one.literal().is_some()) => Size::of(1_000.0),
                    _ => self.any(Why::Number),
                };
                self.charge(Kind::Compute, &size.scaled(5.0 * NS), None);
                series(size, is_pandas, None)
            }
            "collect_all" => {
                let (size, item, _) = self.all_of(&first)?;
                let item = self.finished(item)?;
                self.list(size, item, None)
            }
            "Config"
            | "set_option"
            | "option_context"
            | "reset_option"
            | "Timestamp"
            | "Timedelta"
            | "Grouper"
            | "NamedAgg"
            | "Period"
            | "DateOffset"
            | "Interval"
            | "get_option"
            | "enable_string_cache"
            | "StringCache"
            | "set_random_seed"
            | "schema"
            | "field"
            | "build_info"
            | "show_versions"
            | "thread_pool_size" => match name {
                "NamedAgg" => Value::Tuple(given.every().cloned().collect()),
                _ => Value::VALUE,
            },
            "parquet.write_table" | "write_csv" | "feather.write_feather" => {
                self.through(given, 5.0, Kind::Save);
                Value::None
            }
            // `pl.List(pl.Int64)`, `pl.Config.set_tbl_rows(20)`, `pd.offsets.Day(1)`
            _ if name.starts_with("Config.")
                || name.starts_with("options.")
                || name.starts_with("offsets.")
                || name.starts_with("tseries.") =>
            {
                Value::VALUE
            }
            _ if name.starts_with(char::is_uppercase) && !name.contains('.')
                || package == "pyarrow" && given.all.is_empty() =>
            {
                Value::VALUE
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
        if let Some(chunk) = given.named("chunksize") {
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
    fn make_table(&mut self, data: &Value, given: &Given) -> Res<Frame> {
        let named = given.get(1, "columns").or(given.named("schema")).cloned();
        let columns = match named {
            Some(Value::Cell(cell)) => Some(self.size_of_cell(cell)),
            Some(Value::Tuple(all)) => Some(Size::of(all.len() as f64)),
            _ => None,
        };
        let few = Size::of(5.0);
        let (rows, own, each) = match data {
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
                    if given.text(1, "orient") == Some("index") {
                        std::mem::swap(&mut rows, &mut count);
                    }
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
                (rows, own.unwrap_or(few), 100.0)
            }
        };
        let made = frame(rows, columns.unwrap_or(own), None);
        self.cells(&made, Kind::Compute, each);
        Ok(made)
    }

    fn concat(&mut self, parts: &Value, is_pandas: bool, given: &Given) -> Res<Value> {
        let is_wide = given.number(1, "axis") == Some(1.0)
            || given.text(1, "axis") == Some("columns")
            || given.text(1, "how") == Some("horizontal");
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
                    if let Some(own) = &frame.waits {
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
        if let "fold" | "reduce" | "map_batches" | "map_groups" = name {
            return self.stop_at_call(name);
        }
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
                if all.is_empty() {
                    all.extend(self.cells[*cell].item.clone());
                }
                let mut found = Vec::new();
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
                        ..Grouped {
                            frame: one.frame.clone(),
                            ..**one
                        }
                    };
                    let done = self.aside(|reader| reader.call_on_groups(&eager, name, given))?;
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
                    Ok(later(done.0, &waits, done.1))
                }
                None if name == "collect" => Ok(of.clone()),
                None => self.call_on_frame(one, name, given),
            },
            _ => self.stop_at_call(name),
        }
    }

    fn call_on_frame(&mut self, of: &Frame, name: &str, given: &Given) -> Res<Value> {
        let first = given.all.first().cloned();
        let same = || of.clone();
        let speed = if of.pandas { 4.0 } else { 1.5 };
        let with_rows = |rows: Size| table(Frame { rows, ..of.clone() });
        Ok(match name {
            "select" | "with_columns" | "select_seq" | "with_columns_seq" | "assign" => {
                let mut all = Vec::new();
                let mut count = 0.0;
                for value in given.every().cloned().collect::<Vec<_>>() {
                    if value.is_function() {
                        // `df.assign(total=lambda df: …)`
                        self.call(&value, Given::of(table(same())))?;
                    }
                    let found = self.expressions(&value)?;
                    count += found.len().max(1) as f64;
                    all.extend(found);
                }
                self.run_expressions(&all, &of.rows, None, &of.name)?;
                let mut made = same();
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
                self.sort(&of.rows, 8.0, of.name.clone());
                self.cells(of, Kind::Compute, speed);
                table(same())
            }
            "head" | "tail" | "limit" | "sample" | "nlargest" | "nsmallest" | "top_k"
            | "bottom_k" | "slice" => {
                let place = usize::from(name == "slice");
                let named = ["n", "k", "length"]
                    .iter()
                    .find_map(|name| given.named(name));
                let count = given.all.get(place).or(named).cloned();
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
            "group_by" | "groupby" | "group_by_dynamic" | "resample" | "rolling"
                if !(of.pandas && name == "rolling") =>
            {
                let mut all = Vec::new();
                for value in given.every().cloned().collect::<Vec<_>>() {
                    all.extend(self.expressions(&value)?);
                }
                self.run_expressions(&all, &of.rows, None, &of.name)?;
                self.charge(Kind::Group, &of.rows.scaled(30.0 * NS), of.name.clone());
                self.groups(of, false)
            }
            "partition_by" => {
                self.charge(Kind::Group, &of.rows.scaled(30.0 * NS), of.name.clone());
                let Value::Grouped(grouped) = self.groups(of, false) else {
                    return self.stop_at_call(name);
                };
                let count = Size::symbol(grouped.groups);
                self.list(count, group(&grouped), of.name.clone())
            }
            "join" | "merge" | "join_asof" | "merge_asof" | "merge_ordered" => {
                self.join_tables(of, name, given)?
            }
            "join_where" => return self.stop_at_call(name),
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
                let orient = given.text(0, "orient").unwrap_or("").to_owned();
                self.cells(of, Kind::Loops, 60.0);
                match &orient[..] {
                    "records" => self.list(of.rows.clone(), Value::ROW, of.name.clone()),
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
                let each = given.number(0, "n_rows").unwrap_or(10_000.0).max(1.0);
                let part = with_rows(Size::of(each));
                Value::items(of.rows.scaled(1.0 / each), part, of.name.clone())
            }
            "get_columns" => {
                let list = column(of);
                self.list(of.columns.clone(), list, None)
            }
            "get_column" | "to_series" | "pop" | "get" | "column" | "drop_in_place" => column(of),
            "row" => Value::ROW,
            "apply" => {
                let function = first.unwrap_or(Value::None);
                let by_row = given.number(1, "axis") == Some(1.0)
                    || given.text(1, "axis") == Some("columns");
                if function.literal().is_some() {
                    self.cells(of, Kind::Compute, speed);
                    return Ok(series(of.columns.clone(), true, None));
                }
                if !by_row {
                    let one = Given::of(column(of));
                    self.each_call(&of.columns.clone(), None, &function, &one)?;
                    return Ok(table(same()));
                }
                self.charge(Kind::Loops, &of.rows.scaled(10_000.0 * NS), of.name.clone());
                self.each_call(&of.rows, of.name.clone(), &function, &Given::of(Value::ROW))?;
                column(of)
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
                let mut all = vec![table(same())];
                if name == "pipe" {
                    all.extend(given.all.iter().skip(1).cloned());
                }
                let named = if name == "pipe" {
                    given.named.clone()
                } else {
                    Vec::new()
                };
                let given = Given {
                    all,
                    named,
                    rest: None,
                };
                self.call(&function, given)?
            }
            "agg" | "aggregate" | "transform" => {
                for value in given.every().cloned().collect::<Vec<_>>() {
                    self.run_functions(&value, &of.columns, &column(of))?;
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
                let rows = match of.is_grouped {
                    true => of.rows.clone(),
                    false => self.part_of(&of.rows),
                };
                // More columns than a person can read would be no use.
                table(
                    Frame {
                        columns: Size::of(FEW),
                        is_grouped: true,
                        ..frame(rows, Size::one(), None)
                    }
                    .with_kind(of.pandas),
                )
            }
            "explode" => {
                let whole = match of.rows.terms().next().and_then(|(term, _)| term.only()) {
                    Some((symbol, 1)) if of.is_grouped => self.symbols.whole(symbol),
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

    fn groups(&mut self, of: &Frame, is_column: bool) -> Value {
        let whole = self.symbols.amount(&of.rows);
        let is_few = !self.symbols.is_large(&whole);
        let sure = is_few.then(|| self.smaller(&whole, &Size::of(FEW)));
        let groups = self.symbols.add(SymbolIs::Groups { whole, sure });
        let members = self.symbols.add(SymbolIs::Members { groups });
        Value::Grouped(Rc::new(Grouped {
            frame: of.clone(),
            groups,
            members,
            is_column,
        }))
    }

    fn join_tables(&mut self, of: &Frame, name: &str, given: &Given) -> Res<Value> {
        let named = given.named("right").or(given.named("other"));
        let other = given.all.first().or(named).cloned().unwrap_or(Value::None);
        let other = self.finished(other)?;
        let other = match &other {
            Value::Frame(other) => Frame::clone(other),
            Value::Series(other) => frame(other.rows.clone(), Size::one(), other.name.clone()),
            _ => return self.stop_at_call(name),
        };
        let how = given
            .named("how")
            .and_then(Value::literal)
            .unwrap_or("inner")
            .to_owned();
        let both_rows = of.rows.plus(&other.rows);
        let rows = match &how[..] {
            "cross" => self.symbols.times(&of.rows, &other.rows),
            // The same rows again: how many fit to each other depends on the column.
            _ if name != "join_asof"
                && name != "merge_asof"
                && of.name.is_some()
                && of.name == other.name
                && !of.is_grouped
                && !other.is_grouped
                && !matches!(&how[..], "semi" | "anti")
                && given.named("validate").is_none() =>
            {
                let whole = self.symbols.amount(&other.rows);
                let same = self.part_of(&whole);
                self.symbols.times(&of.rows, &same)
            }
            "semi" | "anti" => of.rows.scaled(SOME),
            "left" => of.rows.clone(),
            "outer" | "full" => both_rows.clone(),
            _ if name.ends_with("asof") => of.rows.clone(),
            _ => self.larger(&of.rows, &other.rows),
        };
        self.charge(Kind::Match, &both_rows.scaled(40.0 * NS), of.name.clone());
        if name == "merge_ordered" {
            self.sort(&both_rows, 8.0, None);
        }
        let made = Frame {
            rows,
            columns: of.columns.plus(&other.columns),
            is_grouped: of.is_grouped && other.is_grouped,
            ..of.clone()
        };
        self.cells(&made, Kind::Match, if of.pandas { 5.0 } else { 2.0 });
        Ok(table(made))
    }

    /// Functions of the user that get a whole column, also in a list or a dict.
    fn run_functions(&mut self, value: &Value, turns: &Size, item: &Value) -> Res<()> {
        let all = match value {
            Value::Function(_) | Value::Known(_) | Value::Partial(_) | Value::Class(_) => {
                self.each_call(turns, None, value, &Given::of(item.clone()))?;
                return Ok(());
            }
            Value::Tuple(all) => all.to_vec(),
            Value::Cell(cell) => {
                let found = &self.cells[*cell];
                let mut all: Vec<Value> = found.fixed.clone().unwrap_or_default();
                all.extend(found.fields.values().cloned());
                all.extend(found.item.clone().filter(|_| found.fixed.is_none()));
                all
            }
            _ => return Ok(()),
        };
        for one in all {
            if !matches!((&one, value), (Value::Cell(a), Value::Cell(b)) if a == b) {
                self.run_functions(&one, turns, item)?;
            }
        }
        Ok(())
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
                    if let Some(function) = first.filter(|one| matches!(one, Value::Function(_))) {
                        self.each_call(&rows, over.clone(), &function, &Given::of(Value::VALUE))?;
                    }
                    self.charge(Kind::Compute, &rows.scaled(each * NS), over);
                    same()
                }
                _ => return self.unless_small(&rows, rest, given),
            });
        }
        Ok(match name {
            "apply" | "map" | "map_elements" | "transform" | "agg" => {
                let function = first.unwrap_or(Value::None);
                if let (true, Value::Function(_) | Value::Known(_) | Value::Partial(_)) =
                    (name != "agg", &function)
                {
                    self.charge(Kind::Loops, &rows.scaled(150.0 * NS), over.clone());
                    self.each_call(&rows, over, &function, &Given::of(Value::VALUE))?;
                } else {
                    self.run_functions(&function, &Size::one(), &same())?;
                    self.charge(Kind::Compute, &rows.scaled(30.0 * NS), over);
                }
                if name == "agg" { Value::VALUE } else { same() }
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
                self.groups(&own, true)
            }
            "to_frame" | "reset_index" => {
                let columns = if name == "to_frame" { 1.0 } else { 2.0 };
                table(frame(rows, Size::of(columns), over).with_kind(of.pandas))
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
                let rows = match (first, given.named("frac")) {
                    (_, Some(_)) => rows.scaled(SOME),
                    (Some(count), _) => {
                        let count = self.as_number(&count);
                        self.smaller(&count, &rows)
                    }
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
        let one_each = |columns: Size| match of.is_column {
            true => series(groups.clone(), of.frame.pandas, None),
            false => table(Frame {
                rows: groups.clone(),
                columns,
                is_grouped: true,
                name: None,
                ..of.frame.clone()
            }),
        };
        let columns = series(Size::symbol(of.members), of.frame.pandas, None);
        let cells = self.symbols.times(&rows, &count);
        Ok(match name {
            "agg" | "aggregate" => {
                let mut all = Vec::new();
                for value in given.every().cloned().collect::<Vec<_>>() {
                    all.extend(self.expressions(&value)?);
                    self.run_functions(&value, &groups, &columns)?;
                }
                let places = Some((of.groups, of.members));
                self.run_expressions(&all, &rows, places, &over)?;
                self.charge(Kind::Group, &rows.scaled(10.0 * NS), over);
                one_each(Size::of(
                    (all.len() + given.named.len()).max(1) as f64 + 1.0,
                ))
            }
            "apply" | "map_groups" | "pipe" => {
                let Some(function) = first else {
                    return self.stop_at_call(name);
                };
                let mut item = Given::of(part);
                item.all.extend(given.all.iter().skip(1).cloned());
                item.named.clone_from(&given.named);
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
                    _ => one_each(count),
                }
            }
            _ if has(WINDOWS, name) => {
                self.check_window(given)?;
                method(&whole, name)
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
                let given = Given {
                    all: std::iter::once(Value::Expr(Rc::new(made)))
                        .chain(given.all.iter().skip(1).cloned())
                        .collect(),
                    ..given.clone()
                };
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
                    "loc" | "iloc" | "at" | "iat" => self.located(inner, key)?,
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
                    ..**grouped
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
                Value::Tuple(_) if !one.pandas => self.located(&of, key)?,
                Value::Number(_) if !one.pandas => table(Frame {
                    rows: Size::one(),
                    ..Frame::clone(one)
                }),
                _ => column(one),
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
    fn located(&mut self, of: &Value, key: &Value) -> Res<Value> {
        let (row, names) = match key {
            Value::Tuple(parts) if parts.len() == 2 => (parts[0].clone(), Some(parts[1].clone())),
            key => (key.clone(), None),
        };
        self.work(1_000.0 * NS);
        let is_one = matches!(
            row,
            Value::Small(_) | Value::Number(_) | Value::Text(..) | Value::Tuple(_)
        );
        let of = match (of, &names) {
            (Value::Frame(_), None) if is_one => return Ok(Value::ROW),
            (Value::Series(_), _) if is_one => return Ok(Value::VALUE),
            (Value::Frame(one), Some(name)) => match name {
                // All columns.
                Value::None => of.clone(),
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
                    false => series(rows, true, over),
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
            ..*grouped
        })),
        other => other,
    }
}
