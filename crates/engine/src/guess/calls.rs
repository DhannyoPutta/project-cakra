//! What the functions of packages do. This file knows which packages there are, and the
//! standard library. The others have files of their own.
//!
//! The lists hold names that behave alike. A name that is in none of them is unknown, and
//! then the answer is "not known" as soon as it gets anything that can be large.

use std::cell::RefCell;
use std::rc::Rc;

use super::Why;
use super::builtin::{FEW, has};
use super::files::LINE;
use super::size::{Is as SymbolIs, SOME, Size};
use super::tree::{Expr, Is as E, Op};
use super::value::{Content, Given, Is, Items, Number, Object, Scope, TEXT, Value};
use super::walk::{NS, Reader, Res};
use crate::complexity::Kind;

/// The modules of Python itself that a step may use.
const STANDARD: &str = "abc argparse array ast asyncio atexit base64 binascii bisect builtins bz2 \
    calendar cmath codecs collections colorsys concurrent configparser contextlib copy csv \
    ctypes dataclasses datetime decimal difflib email enum errno faulthandler filecmp fnmatch \
    fractions functools gc getpass glob graphlib gzip hashlib heapq hmac html http importlib \
    inspect io ipaddress itertools json keyword linecache locale logging lzma marshal math \
    mimetypes mmap multiprocessing numbers operator os pathlib pickle pkgutil platform pprint \
    queue random re reprlib resource runpy sched secrets select shelve shlex shutil signal \
    socket sqlite3 ssl stat statistics string struct subprocess sys sysconfig tarfile tempfile \
    textwrap threading time timeit token tokenize tomllib traceback tracemalloc types typing \
    unicodedata unittest urllib uuid warnings weakref xml zipfile zlib zoneinfo __future__ \
    typing_extensions";

const PACKAGES: &str = "polars pandas numpy sklearn scipy matplotlib seaborn pyarrow tqdm requests \
    httpx dateutil pytz numba joblib";

/// These start other programs, make code on the way, or go through data in a language of
/// their own. What they get says nothing about what they do.
const NEVER: &str = "subprocess os.system os.popen os.fork os.posix_spawn ctypes importlib runpy \
    sqlite3 unittest pickle.load pickle.loads pickle.Unpickler marshal shelve socket \
    multiprocessing.shared_memory types.FunctionType types.CodeType inspect mmap \
    asyncio.create_subprocess_exec asyncio.create_subprocess_shell queue select sched \
    polars.SQLContext polars.sql polars.sql_expr polars.read_database polars.read_database_uri \
    pandas.read_sql pandas.read_sql_query pandas.read_sql_table pandas.eval pandas.read_clipboard \
    numba.cfunc numpy.ctypeslib scipy.LowLevelCallable timeit resource";

/// These change what Python or a package does from there on.
const PATCHES: &str = "sys.settrace sys.setprofile threading.settrace threading.setprofile \
    polars.api pandas.api.extensions sys.addaudithook unittest.mock.patch codecs.register \
    numpy.seterrcall sys.set_asyncgen_hooks";

/// Their work never depends on how much there is, and what they give is small.
const SMALL: &str = "time datetime uuid warnings calendar zoneinfo platform getpass secrets \
    locale traceback gc enum abc typing typing_extensions.TypeAlias numbers atexit signal threading \
    os.getenv os.environ os.cpu_count os.getcwd os.getpid os.makedirs os.mkdir os.remove \
    os.unlink os.rmdir os.rename os.replace os.stat os.chdir os.path.exists os.path.isfile \
    os.path.isdir os.path.getsize os.path.getmtime os.urandom os.get_terminal_size os.access \
    os.umask os.chmod os.sched_getaffinity os.process_cpu_count \
    sys.exit sys.version sys.version_info sys.platform sys.maxsize sys.path \
    sys.executable sys.stdout.flush sys.stderr.flush sys.setrecursionlimit sys.modules \
    sys.getrecursionlimit sys.stdout.reconfigure sys.byteorder sys.float_info \
    random.random random.randint random.uniform random.gauss random.seed random.randrange \
    random.betavariate random.expovariate random.normalvariate \
    random.triangular random.lognormvariate random.vonmisesvariate random.gammavariate \
    random.paretovariate random.weibullvariate random.getstate \
    random.setstate \
    math.sqrt math.exp math.log1p math.expm1 math.sin math.cos \
    math.tan math.asin math.acos math.atan math.atan2 math.sinh math.cosh math.tanh math.hypot \
    math.pow math.fabs math.isclose math.isnan math.isinf math.isfinite math.radians \
    math.degrees math.erf math.erfc math.gamma math.lgamma math.copysign math.fmod math.modf \
    math.frexp math.ldexp math.nan math.inf math.cbrt math.exp2 \
    decimal fractions ipaddress colorsys unicodedata string.Template string.capwords \
    shutil.rmtree shutil.which shutil.disk_usage shutil.get_terminal_size tracemalloc \
    dateutil pytz logging.getLevelName logging.StreamHandler logging.FileHandler \
    logging.Formatter struct.pack struct.unpack struct.calcsize fnmatch.fnmatch \
    urllib.parse mimetypes contextlib.nullcontext contextlib.suppress shlex errno stat token \
    keyword argparse configparser faulthandler \
    datetime.timedelta datetime.date datetime.datetime datetime.datetime.fromtimestamp \
    decimal.Decimal fractions.Fraction os.environ.get contextlib.nullcontext";

/// These leave a function what it is when they are written above it.
const KEEPS: &str = "functools.lru_cache functools.cache functools.cached_property \
    builtins.staticmethod builtins.classmethod builtins.property contextlib.contextmanager \
    abc.abstractmethod typing.overload typing.final typing.override typing.no_type_check \
    typing_extensions.override numba.jit numba.njit atexit.register typing_extensions.deprecated \
    warnings.deprecated";

/// Whether a list has this path, or something that it belongs to.
pub(super) fn covers(list: &str, path: &str) -> bool {
    let mut part = path;
    loop {
        if has(list, part) {
            return true;
        }
        match part.rsplit_once('.') {
            Some((before, _)) => part = before,
            None => return false,
        }
    }
}

pub(super) fn is_standard(first: &str) -> bool {
    has(STANDARD, first)
}

pub(super) fn is_package(first: &str) -> bool {
    has(PACKAGES, first)
}

pub(super) fn is_never_known(path: &str) -> bool {
    covers(NEVER, path)
}

pub(super) fn keeps_function(path: &str) -> bool {
    has(KEEPS, path)
}

/// What stands under a name in a package, if that is a value.
pub(super) fn constant(path: &str) -> Option<Value> {
    Some(match path {
        "math.pi" | "numpy.pi" | "scipy.pi" => Value::exactly(std::f64::consts::PI),
        "math.e" | "numpy.e" => Value::exactly(std::f64::consts::E),
        "math.tau" => Value::exactly(std::f64::consts::TAU),
        "math.inf" | "math.nan" | "numpy.inf" | "numpy.nan" | "pandas.NA" | "pandas.NaT" => {
            Value::VALUE
        }
        "os.sep"
        | "os.linesep"
        | "sys.version"
        | "sys.platform"
        | "sys.executable"
        | "polars.__version__"
        | "pandas.__version__"
        | "numpy.__version__"
        | "string.ascii_lowercase"
        | "string.ascii_uppercase"
        | "string.ascii_letters"
        | "string.digits"
        | "string.punctuation"
        | "string.whitespace" => Value::text(),
        _ => return None,
    })
}

/// Something that a package made out of others.
pub(super) fn made(path: &str, parts: Vec<Value>, times: Size) -> Value {
    Value::Object(Rc::new(Object {
        path: Rc::from(path),
        parts,
        times,
        fed: RefCell::new(Size::one()),
    }))
}

impl Reader<'_> {
    pub fn call_known(&mut self, path: &str, given: &Given) -> Res<Value> {
        if covers(PATCHES, path) {
            return self.stop(Why::Patched);
        }
        if is_never_known(path) {
            return self.stop_at_call(path);
        }
        let (first, rest) = path.split_once('.').unwrap_or((path, ""));
        let last = path.rsplit('.').next().unwrap_or(path);
        let (group, name) = match (first, rest) {
            ("builtins", _) => ("python", rest),
            ("numpy", _) => match rest.strip_prefix("random.") {
                Some(name) => ("numpy.random", name),
                None => ("numpy", rest),
            },
            ("scipy", _) => match rest.strip_prefix("linalg.") {
                Some(name) => ("scipy.linalg", name),
                None if rest.starts_with("fft") => ("numpy", rest),
                None => ("scipy", rest),
            },
            ("sklearn" | "seaborn", _) => (first, last),
            ("matplotlib", _) => ("drawing", last),
            ("polars" | "pandas" | "pyarrow", _) => (first, rest),
            ("collections" | "itertools" | "functools" | "re" | "heapq" | "bisect", _) => {
                (first, rest)
            }
            ("concurrent" | "multiprocessing" | "asyncio" | "joblib" | "threading", _) => {
                ("together", last)
            }
            _ if super::arguments::find("files", path).is_some() => ("files", path),
            _ => ("standard", path),
        };
        let Some(given) = &self.fitting(group, name, given)? else {
            return self.call_unlisted(path, given);
        };
        match first {
            "builtins" => self.call_builtin(rest, given),
            "polars" | "pandas" | "pyarrow" => self.call_tables(path, given),
            "numpy" => self.call_numpy(rest, given),
            "sklearn" | "scipy" | "matplotlib" | "seaborn" => self.call_models(path, given),
            _ => self.call_standard(path, given),
        }
    }

    /// A function that has no line in `arguments.txt`.
    fn call_unlisted(&mut self, path: &str, given: &Given) -> Res<Value> {
        let (first, rest) = path.split_once('.').unwrap_or((path, ""));
        let last = path.rsplit('.').next().unwrap_or(path);
        let is_free = match first {
            "builtins" if rest.ends_with("Error") || rest.ends_with("Warning") => true,
            "builtins" => return self.call_builtin(rest, given),
            "matplotlib" => return self.call_models(path, given),
            // Making one takes no time. What it does with the data later is the question.
            "sklearn" if last.starts_with(char::is_uppercase) => {
                return Ok(made(path, given.every().cloned().collect(), Size::one()));
            }
            "polars" | "pandas" | "pyarrow" => super::tables::is_setting(first, rest),
            "numpy" => super::arrays::is_setting(rest),
            "sklearn" | "scipy" | "seaborn" => false,
            _ => covers(SMALL, path),
        };
        // A list has it by its own name, and not only the module that it is in. One number
        // is no more work for these than another.
        let is_named = is_free && (is_package(first) || has(SMALL, path));
        let has_large = given.every().cloned().collect::<Vec<_>>();
        let has_large = has_large.iter().any(|one| {
            let is_number = is_named && matches!(one, Value::Number(_));
            !is_number && self.depends(one, 0) || self.has_function(one, 0)
        });
        match is_free && !has_large {
            true => {
                self.work(200.0 * NS);
                Ok(Value::VALUE)
            }
            // They keep the function, and nobody knows what calls it or how often.
            false if is_free => self.stop_at_call(path),
            false => self.call_unknown(&Value::known(path), path, given),
        }
    }

    /// Goes once through everything that a function gets.
    pub fn through(&mut self, given: &Given, each: f64, kind: Kind) -> Size {
        let mut all = Size::default();
        for value in given.every().cloned().collect::<Vec<_>>() {
            all = all.plus(&self.volume(&value));
        }
        self.charge(kind, &all.scaled(each * NS), None);
        all
    }

    /// Calls what a function gets to call, once. For what it calls more often there is
    /// `each_call`.
    fn call_standard(&mut self, path: &str, given: &Given) -> Res<Value> {
        let (module, name) = path.split_once('.').unwrap_or((path, ""));
        let first = given.all.first().cloned().unwrap_or(Value::None);
        match module {
            "collections" => return self.call_collections(name, given),
            "itertools" => return self.call_itertools(name, given),
            "functools" => return self.call_functools(name, given),
            "heapq" | "bisect" => return self.call_heap(name, given),
            "re" => return self.call_re(name, given),
            "pathlib" | "os" | "shutil" | "glob" | "tempfile" | "io" | "gzip" | "bz2" | "lzma"
            | "json" | "csv" | "codecs"
                if let Some(value) = self.call_files(path, given)? =>
            {
                return Ok(value);
            }
            "concurrent" | "multiprocessing" | "asyncio" | "joblib" | "threading" => {
                return self.call_together(path, given);
            }
            _ => {}
        }
        Ok(match path {
            "time.sleep" => {
                let long = self.as_number(&first).scaled(1e9 * NS);
                self.charge(Kind::Loops, &long, None);
                Value::None
            }
            "math.floor" | "math.ceil" | "math.trunc" => {
                self.call_builtin("int", &Given::of(first))?
            }
            "math.comb" | "math.factorial" | "math.perm" | "math.gcd" | "math.lcm"
            | "math.isqrt" => {
                for one in given.all.clone() {
                    // The answer has more digits than anyone would write down.
                    if let Value::Number(Number { size, .. }) = &one
                        && matches!(name, "comb" | "factorial" | "perm")
                        && self.symbols.is_large(size)
                    {
                        return self.stop_at_call(name);
                    }
                }
                self.through(given, 30.0, Kind::Loops);
                match first {
                    Value::Number(_) => Value::number(self.any(Why::Number)),
                    _ => Value::VALUE,
                }
            }
            "math.log" | "math.log2" | "math.log10" => match &first {
                Value::Number(Number { size, .. }) if self.symbols.is_large(size) => {
                    let size = self.symbols.amount(size);
                    Value::number(size.log_of())
                }
                _ => Value::VALUE,
            },
            // Python keeps all digits of whole numbers.
            "math.prod" if self.is_large(&first) => return self.stop_at_call(name),
            "random.shuffle" => {
                let size = self.size(&first).unwrap_or_else(Size::one);
                self.charge(Kind::Loops, &size.scaled(400.0 * NS), None);
                Value::None
            }
            "random.sample" | "random.choices" => {
                let count = match given.named("k").cloned() {
                    Some(count) => self.as_number(&count),
                    None => Size::one(),
                };
                self.charge(Kind::Loops, &count.scaled(400.0 * NS), None);
                let item = self.iterate(&first)?.item;
                self.list(count, item, None)
            }
            "sys.getsizeof" => Value::VALUE,
            "random.choice" => self.iterate(&first)?.item,
            "random.Random" | "random.SystemRandom" => Value::known("random"),
            "logging.getLogger" => Value::known("logging"),
            "statistics.median"
            | "statistics.quantiles"
            | "statistics.median_low"
            | "statistics.median_high"
            | "statistics.multimode"
            | "statistics.mode" => {
                let (size, _, over) = self.all_of(&first)?;
                self.sort(&size, 8.0, over);
                match name {
                    "quantiles" | "multimode" => self.list(Size::of(FEW), Value::VALUE, None),
                    _ => Value::VALUE,
                }
            }
            _ if module == "statistics" => {
                let (size, _, over) = self.all_of(&first)?;
                let each = if name == "fmean" { 30.0 } else { 600.0 };
                self.charge(Kind::Compute, &size.scaled(each * NS), over);
                Value::VALUE
            }
            "copy.copy" | "copy.deepcopy" => {
                let size = match name {
                    "copy" => self.size(&first).unwrap_or_else(Size::one),
                    _ => self.volume(&first).scaled(60.0),
                };
                self.charge(Kind::Loops, &size.scaled(5.0 * NS), None);
                match &first {
                    Value::Cell(cell) => self.copy(*cell),
                    _ => first,
                }
            }
            "contextlib.closing" => first,
            "contextlib.redirect_stdout" | "contextlib.redirect_stderr" => Value::None,
            "dataclasses.field" => {
                let makes = given.named("default_factory").cloned();
                made(
                    "dataclasses.field",
                    makes.into_iter().collect(),
                    Size::one(),
                )
            }
            "dataclasses.dataclass" => Value::known("dataclasses.dataclass"),
            "dataclasses.replace" => {
                let Value::Cell(cell) = &first else {
                    return self.stop_at_call(name);
                };
                let new = self.copy(*cell);
                if let Value::Cell(new) = new {
                    self.cells[new].fields.extend(given.named.iter().cloned());
                }
                new
            }
            "dataclasses.asdict" => {
                let size = self.volume(&first);
                self.charge(Kind::Loops, &size.scaled(500.0 * NS), None);
                match &first {
                    Value::Cell(cell) => {
                        let copy = self.copy(*cell);
                        if let Value::Cell(copy) = copy {
                            self.cells[copy].is = Is::Dict;
                            self.cells[copy].class = None;
                            self.cells[copy].size = Size::default();
                        }
                        copy
                    }
                    _ => Value::VALUE,
                }
            }
            "operator.itemgetter" | "operator.attrgetter" => {
                let is_long = |one: &Value| one.literal().is_some_and(|one| one.contains('.'));
                match name == "attrgetter" && given.all.iter().any(is_long) {
                    true => return self.stop_at_call(path),
                    false => made(path, given.all.clone(), Size::one()),
                }
            }
            _ if module == "operator" => {
                let [one, other] = &given.all[..] else {
                    return self.stop_at_call(path);
                };
                let op = match name {
                    "add" | "iadd" | "concat" => Op::Add,
                    "sub" => Op::Subtract,
                    "mul" => Op::Multiply,
                    "truediv" => Op::Divide,
                    "floordiv" => Op::Whole,
                    "mod" => Op::Modulo,
                    "pow" => Op::Power,
                    "and_" => Op::And,
                    "or_" => Op::Or,
                    "xor" => Op::Xor,
                    "matmul" => Op::Matrix,
                    "getitem" => return self.item(one, &nothing(), other),
                    "contains" => return self.look_for(other, one),
                    _ => return self.stop_at_call(path),
                };
                self.binary(op, one, other)?
            }
            "types.SimpleNamespace" => {
                let made = self.cell(Is::Instance, Size::one(), None);
                if let Value::Cell(cell) = made {
                    self.cells[cell].fields = given.named.iter().cloned().collect();
                }
                made
            }
            "string.Formatter"
            | "difflib.SequenceMatcher"
            | "difflib.ndiff"
            | "difflib.unified_diff" => {
                self.work(20_000.0 * NS);
                Value::VALUE
            }
            "difflib.get_close_matches" => {
                let words = given
                    .get(1, "possibilities")
                    .cloned()
                    .unwrap_or(Value::None);
                let (size, _, over) = self.all_of(&words)?;
                self.charge(Kind::Loops, &size.scaled(20_000.0 * NS), over);
                self.list(Size::of(3.0), Value::text(), None)
            }
            "tqdm.tqdm" | "tqdm.auto.tqdm" | "tqdm.notebook.tqdm" => match first {
                // `tqdm(total=100)`
                Value::None => Value::VALUE,
                first => Value::Items(Rc::new(self.iterate(&first)?)),
            },
            "tqdm.trange" | "tqdm.auto.trange" => self.call_builtin("range", given)?,
            _ if module == "urllib" && name.starts_with("request")
                || module == "requests"
                || module == "httpx" =>
            {
                let sent = self.through(given, 5.0, Kind::Loops);
                self.work(1e6 * NS);
                // What comes back can be as much as what was sent.
                match self.symbols.is_large(&sent) {
                    true => self.unknown_large("this"),
                    false => self.unknown("this"),
                }
            }
            "html.escape" | "html.unescape" | "pickle.dumps" | "pprint.pformat"
            | "textwrap.dedent" | "textwrap.indent" | "textwrap.fill" | "textwrap.shorten" => {
                let size = self.through(given, 10.0, Kind::Loops);
                Value::Text(size, None)
            }
            _ if name.ends_with("compress")
                || module == "base64"
                || module == "codecs"
                || name.ends_with("lify") =>
            {
                let size = self.through(given, 10.0, Kind::Loops);
                Value::Text(size, None)
            }
            // They go through everything that they get once, and give something small.
            _ => {
                self.through(given, 10.0, Kind::Loops);
                match module {
                    "hashlib" | "hmac" if name != "compare_digest" => Value::object(module),
                    _ => Value::VALUE,
                }
            }
        })
    }

    fn call_collections(&mut self, name: &str, given: &Given) -> Res<Value> {
        let first = given.all.first().cloned();
        Ok(match name {
            "defaultdict" => {
                let made = self.cell(Is::Dict, Size::default(), None);
                if let Value::Cell(cell) = made {
                    self.cells[cell].makes = first.filter(|one| !matches!(one, Value::None));
                    if let Some(more) = given.all.get(1) {
                        self.update(cell, more)?;
                    }
                    self.cells[cell].fields.extend(given.named.iter().cloned());
                }
                made
            }
            "Counter" => {
                let made = self.cell(Is::Dict, Size::default(), None);
                if let Value::Cell(cell) = made {
                    self.cells[cell].makes = Some(Value::known("builtins.int"));
                    if let Some(first) = &first {
                        self.count_up(cell, first)?;
                    }
                    self.cells[cell].fields.extend(given.named.iter().cloned());
                }
                made
            }
            "OrderedDict" => self.call_builtin("dict", given)?,
            "deque" => {
                let made = self.cell(Is::Deque, Size::default(), None);
                if let Value::Cell(cell) = made {
                    if let Some(first) = &first {
                        let (size, item, over) = self.all_of(first)?;
                        self.charge(Kind::Loops, &size.scaled(5.0 * NS), over.clone());
                        let found = &mut self.cells[cell];
                        (found.size, found.item, found.name) = (size, Some(item), over);
                    }
                    if let Some(most) = given.get(1, "maxlen").cloned()
                        && !matches!(most, Value::None)
                    {
                        let most = self.as_number(&most);
                        self.cells[cell].size = most.clone();
                        self.cells[cell].most = Some(most);
                    }
                }
                made
            }
            "namedtuple" => made("collections.namedtuple", Vec::new(), Size::one()),
            _ => return self.stop_at_call(name),
        })
    }

    /// Counts how often each item is there.
    pub fn count_up(&mut self, cell: usize, value: &Value) -> Res<()> {
        if let Value::Cell(from) = value
            && self.cells[*from].is == Is::Dict
        {
            return self.update(cell, value);
        }
        let (size, item, _) = self.all_of(value)?;
        self.charge(Kind::Group, &size.scaled(40.0 * NS), None);
        let turns = self.turns_since(self.cells[cell].born);
        let more = self.symbols.amount(&self.symbols.times(&size, &turns));
        let more = self.different(&more, &item);
        let is_growing = self.loops.len() > self.cells[cell].born;
        let found = &mut self.cells[cell];
        found.size = found.size.plus(&more);
        found.has_grown |= is_growing;
        (found.key, found.item) = (Some(item), Some(Value::VALUE));
        Ok(())
    }

    fn call_itertools(&mut self, name: &str, given: &Given) -> Res<Value> {
        let first = given.all.first().cloned().unwrap_or(Value::None);
        let every: Vec<Value> = given.all.iter().chain(&given.rest).cloned().collect();
        // Those are not counted here, so nobody knows what comes out.
        if given.rest.is_some() && name != "chain" {
            return self.stop_at_call(name);
        }
        let endless = |item| {
            Value::Items(Rc::new(Items {
                size: None,
                item,
                name: None,
            }))
        };
        Ok(match name {
            "count" => endless(Value::number(self.any(Why::Number))),
            "cycle" => endless(self.iterate(&first)?.item),
            "repeat" => match given.named("times") {
                Some(times) => {
                    let times = self.as_number(times);
                    Value::items(times, first, None)
                }
                None => endless(first),
            },
            "chain" => {
                let (mut sum, mut item, mut over) = (Size::default(), Value::Unset, None);
                for value in &given.all {
                    let (size, one, name) = self.all_of(value)?;
                    sum = sum.plus(&size);
                    item = self.join(&item, &one);
                    over = over.or(name);
                }
                if let Some(rest) = &given.rest {
                    return self.flat(rest);
                }
                Value::items(sum, item, over)
            }
            "chain.from_iterable" => self.flat(&first)?,
            "islice" => {
                let items = self.iterate(&first)?;
                let parts = match &given.all[..] {
                    [_, stop] => [None, Some(stop.clone()), None],
                    [_, start, stop, rest @ ..] => [
                        Some(start.clone()),
                        Some(stop.clone()),
                        rest.first().cloned(),
                    ],
                    _ => [None, None, None],
                };
                let size = match (&items.size, &parts[1]) {
                    (Some(whole), _) => self.length(whole, &parts),
                    (None, Some(stop)) => self.as_number(stop),
                    (None, None) => return self.stop(Why::Turns),
                };
                Value::items(size, items.item, items.name)
            }
            "product" | "combinations" | "permutations" | "combinations_with_replacement" => {
                let mut sizes = Vec::new();
                let (mut all, mut over) = (Vec::new(), None);
                let count = if name == "product" { every.len() } else { 1 };
                for value in every.iter().take(count) {
                    let (size, item, name) = self.all_of(value)?;
                    sizes.push(size);
                    all.push(item);
                    over = over.or(name);
                }
                let times = match name {
                    "product" if given.named("repeat").is_none() => 1.0,
                    "product" => match given.number(99, "repeat") {
                        Some(times) => times,
                        None => return self.stop(Why::Number),
                    },
                    _ => match given.number(1, "r") {
                        Some(times) => times,
                        None if name == "permutations" && given.named("r").is_none() => 99.0,
                        None => return self.stop(Why::Number),
                    },
                };
                if !(0.0..=8.0).contains(&times) {
                    return match sizes.iter().any(|size| self.symbols.is_large(size)) {
                        true => self.stop_at_call(name),
                        false => Ok(Value::items(Size::of(1e4), Value::VALUE, None)),
                    };
                }
                let mut size = Size::one();
                for _ in 0..times as usize {
                    for one in &sizes {
                        size = self.symbols.times(&size, one);
                    }
                }
                let same = match name {
                    "product" | "permutations" => 1.0,
                    // So many orders are the same.
                    _ => (1..=times as u32).map(f64::from).product(),
                };
                let items: Vec<Value> = (0..times as usize).flat_map(|_| all.clone()).collect();
                Value::items(size.scaled(1.0 / same), Value::Tuple(items.into()), over)
            }
            "groupby" => {
                let (size, item, over) = self.all_of(&first)?;
                if let Some(key) = given.named("key").filter(|key| !matches!(key, Value::None)) {
                    let key = key.clone();
                    self.each_call(&size, over.clone(), &key, &Given::of(item.clone()))?;
                }
                let whole = self.symbols.amount(&size);
                let groups = SymbolIs::Groups { whole, sure: None };
                let groups = self.symbols.add(groups);
                let members = self.symbols.add(SymbolIs::Members { groups });
                let part = Value::items(Size::symbol(members), item, over.clone());
                let item = Value::Tuple([Value::VALUE, part].into());
                Value::items(Size::symbol(groups), item, over)
            }
            "accumulate" => {
                let (size, _, over) = self.all_of(&first)?;
                self.charge(Kind::Loops, &size.scaled(30.0 * NS), over.clone());
                let add = Value::known("operator.add");
                let function = given
                    .named("func")
                    .filter(|one| !matches!(one, Value::None));
                let function = function.cloned().unwrap_or(add);
                let start = given.named("initial").cloned();
                let sum = self.fold(&function, &first, start)?;
                // Each one of them can be longer than the one before.
                if self.is_large(&sum) {
                    return self.stop_at_call(name);
                }
                let gives = match sum {
                    Value::Number(_) => Value::number(self.any(Why::Number)),
                    sum => sum,
                };
                Value::items(size, gives, over)
            }
            "takewhile" | "dropwhile" | "filterfalse" | "starmap" => {
                let items = given.all.get(1).cloned().unwrap_or(Value::None);
                let (size, item, over) = self.all_of(&items)?;
                self.charge(Kind::Loops, &size.scaled(30.0 * NS), over.clone());
                let mut gives = item.clone();
                if !matches!(first, Value::None) {
                    let mut own = Given::default();
                    match (name, &item) {
                        ("starmap", Value::Tuple(all)) => own.all = all.to_vec(),
                        ("starmap", _) => own.rest = Some(item.clone()),
                        _ => own.all.push(item.clone()),
                    }
                    let made = self.each_call(&size, over.clone(), &first, &own)?;
                    if name == "starmap" {
                        gives = made;
                    }
                }
                let size = match name {
                    "filterfalse" => size.scaled(SOME),
                    "takewhile" | "dropwhile" => self.part_of(&size),
                    _ => size,
                };
                Value::items(size, gives, over)
            }
            "zip_longest" => {
                let mut size = Size::one();
                let mut all = Vec::new();
                for value in &every {
                    let (one, item, _) = self.all_of(value)?;
                    size = self.larger(&one, &size);
                    all.push(item);
                }
                Value::items(size, Value::Tuple(all.into()), None)
            }
            "tee" => match given.named("n").map(Value::exact) {
                None => Value::Tuple([first.clone(), first].into()),
                Some(Some(count)) if (0.0..=20.0).contains(&count) => {
                    Value::Tuple(vec![first; count as usize].into())
                }
                Some(_) => return self.stop(Why::Number),
            },
            "pairwise" => {
                let (size, item, over) = self.all_of(&first)?;
                Value::items(size, Value::Tuple([item.clone(), item].into()), over)
            }
            "batched" => {
                let (size, item, over) = self.all_of(&first)?;
                let Some(each) = given.number(1, "n").filter(|each| *each >= 1.0) else {
                    return self.stop(Why::Number);
                };
                let part = self.list(Size::of(each), item, over.clone());
                Value::items(size.scaled(1.0 / each), part, over)
            }
            "compress" => {
                let (size, item, over) = self.all_of(&first)?;
                Value::items(size.scaled(SOME), item, over)
            }
            _ => return self.stop_at_call(name),
        })
    }

    /// Calls a function with what came out so far and the next one, as `reduce` does.
    fn fold(&mut self, function: &Value, items: &Value, start: Option<Value>) -> Res<Value> {
        let (size, item, over) = self.all_of(items)?;
        // As if it was written as a loop, because the result can get larger.
        let scope = Scope::inside(None);
        scope.set("result", start.unwrap_or_else(|| item.clone()));
        let names = std::iter::once("result".to_owned()).collect();
        self.repeat(&size, over, &names, &scope, &mut |reader| {
            let old = scope.find("result").unwrap_or(Value::None);
            let given = Given {
                all: vec![old, item.clone()],
                ..Given::default()
            };
            let new = reader.call(function, given)?;
            scope.set("result", new);
            Ok(())
        })?;
        Ok(scope.find("result").unwrap_or(Value::None))
    }

    /// The items of all lists in a list.
    pub fn flat(&mut self, lists: &Value) -> Res<Value> {
        let (count, item, over) = self.all_of(lists)?;
        let (each, item, _) = self.all_of(&item)?;
        let size = self.symbols.times(&count, &each);
        let size = self.symbols.amount(&size);
        Ok(Value::items(size, item, over))
    }

    fn call_functools(&mut self, name: &str, given: &Given) -> Res<Value> {
        let Some(first) = given.all.first().cloned() else {
            return Ok(match name {
                "lru_cache" => Value::known("functools.lru_cache"),
                _ => Value::VALUE,
            });
        };
        Ok(match name {
            "partial" => Value::Partial(Rc::new((first, given.skip(1)))),
            "reduce" => {
                let items = given.all.get(1).cloned().unwrap_or(Value::None);
                self.fold(&first, &items, given.all.get(2).cloned())?
            }
            "wraps" => made("functools.wraps", vec![first], Size::one()),
            "lru_cache" | "cache" if first.is_function() => first,
            "lru_cache" => Value::known("functools.lru_cache"),
            "cmp_to_key" => made("functools.cmp_to_key", vec![first], Size::one()),
            _ => return self.stop_at_call(name),
        })
    }

    fn call_heap(&mut self, name: &str, given: &Given) -> Res<Value> {
        let first = given.all.first().cloned().unwrap_or(Value::None);
        let size = self.size(&first).unwrap_or_else(Size::one);
        let log = size.log_of();
        let item = match &first {
            Value::Cell(cell) => self.cells[*cell].item.clone(),
            _ => None,
        };
        let item = item.unwrap_or(Value::VALUE);
        Ok(match name {
            "heapify" => {
                self.charge(Kind::Loops, &size.scaled(20.0 * NS), None);
                Value::None
            }
            "heappush" | "heappushpop" | "heapreplace" => {
                self.work(80.0 * NS);
                self.charge(Kind::Loops, &log.scaled(5.0 * NS), None);
                if let (Value::Cell(cell), Some(value)) = (&first, given.all.get(1)) {
                    if name == "heappush" {
                        self.grow(*cell, &Size::one());
                    }
                    self.put(*cell, value);
                }
                item
            }
            "heappop" => {
                self.charge(Kind::Loops, &log.scaled(15.0 * NS), None);
                item
            }
            "nlargest" | "nsmallest" => {
                let items = given.all.get(1).cloned().unwrap_or(Value::None);
                let (size, item, over) = self.all_of(&items)?;
                let count = self.as_number(&first);
                self.charge(Kind::Sort, &size.scaled(60.0 * NS), over.clone());
                if self.symbols.is_large(&count) {
                    self.sort(&size, 25.0, over.clone());
                }
                if let Some(key) = given.named("key").filter(|key| !matches!(key, Value::None)) {
                    let key = key.clone();
                    self.each_call(&size, over, &key, &Given::of(item.clone()))?;
                }
                self.list(count, item, None)
            }
            "insort" | "insort_left" | "insort_right" => {
                // Finds the place fast, and then moves everything behind it.
                self.charge(Kind::Loops, &size.scaled(0.5 * NS), None);
                self.work(200.0 * NS);
                if let (Value::Cell(cell), Some(value)) = (&first, given.all.get(1)) {
                    self.grow(*cell, &Size::one());
                    self.put(*cell, value);
                }
                Value::None
            }
            "bisect" | "bisect_left" | "bisect_right" => {
                self.charge(Kind::Loops, &log.scaled(15.0 * NS), None);
                if let Some(key) = given.named("key").cloned() {
                    self.each_call(&log, None, &key, &Given::of(item))?;
                }
                self.counter(Some(&size))
            }
            _ => return self.stop_at_call(name),
        })
    }

    fn call_re(&mut self, name: &str, given: &Given) -> Res<Value> {
        let pattern = given.all.first().cloned().unwrap_or(Value::None);
        if name == "escape" {
            return self.call_method(&pattern, "strip", &Given::default());
        }
        // With all names of a table in it, each search takes longer.
        if self.is_large(&pattern) || self.has_function(&pattern, 0) {
            return self.stop_at_call(name);
        }
        match name {
            "compile" => Ok(Value::object("re.Pattern")),
            _ => self.call_pattern(name, &given.skip(1)),
        }
    }

    /// The methods of a pattern, without the pattern.
    fn call_pattern(&mut self, name: &str, given: &Given) -> Res<Value> {
        let text = given.named("string").cloned().unwrap_or(Value::None);
        let size = match &text {
            // Where it finds something, or that it does not, is in the text.
            Value::Text(size, _) if matches!(name, "search" | "match" | "fullmatch") => {
                self.part_of(size)
            }
            Value::Text(size, _) => size.clone(),
            Value::Unknown(_) if self.is_large(&text) => return self.stop_at_call(name),
            _ => Size::of(TEXT),
        };
        let is_large = self.symbols.is_large(&size);
        if is_large && (given.named("pos").is_some() || given.named("endpos").is_some()) {
            return self.stop_at_call(name);
        }
        self.work(200.0 * NS);
        self.charge(Kind::Compute, &size.scaled(10.0 * NS), None);
        let count = match self.symbols.is_large(&size) {
            true => size.scaled(1.0 / FEW),
            false => Size::of(3.0),
        };
        Ok(match name {
            "search" | "match" | "fullmatch" => Value::VALUE,
            "findall" | "split" => self.list(count, Value::VALUE, None),
            "finditer" => Value::items(count, Value::VALUE, None),
            "sub" | "subn" => {
                let by = given.named("repl").cloned().unwrap_or(Value::None);
                if by.is_function() {
                    self.each_call(&count, None, &by, &Given::of(Value::VALUE))?;
                } else if self.is_large(&by) {
                    return self.stop_at_call(name);
                }
                Value::Text(size, None)
            }
            _ => return self.stop_at_call(name),
        })
    }

    /// Several things at once are as much work as one after another.
    fn call_together(&mut self, path: &str, given: &Given) -> Res<Value> {
        let name = path.rsplit('.').next().unwrap_or(path);
        let first = given.all.first().cloned().unwrap_or(Value::None);
        Ok(match name {
            "ThreadPoolExecutor" | "ProcessPoolExecutor" | "Pool" | "ThreadPool" => {
                self.work(1e6 * NS);
                made("concurrent.Pool", Vec::new(), Size::one())
            }
            "Parallel" => made("joblib.Parallel", Vec::new(), Size::one()),
            "delayed" => first,
            "as_completed" => first,
            "wait" => Value::Tuple([first.clone(), first].into()),
            "run" | "create_task" | "ensure_future" | "wait_for" | "run_until_complete" => first,
            "gather" => match (&given.rest, &given.all[..]) {
                (Some(rest), _) => rest.clone(),
                (None, all) => Value::Tuple(all.to_vec().into()),
            },
            "sleep" => Value::None,
            "to_thread" => self.call(&first, given.skip(1))?,
            "Thread" | "Process" => {
                self.work(1e5 * NS);
                let Some(target) = given.named("target").cloned() else {
                    return self.stop_at_call(name);
                };
                let arguments = self.packed(given.named("args"), given.named("kwargs"))?;
                self.call(&target, arguments)?;
                Value::VALUE
            }
            "cpu_count" | "Lock" | "RLock" | "Semaphore" | "Event" | "current_thread"
            | "get_ident" | "active_count" | "BoundedSemaphore" | "local" | "freeze_support"
            | "set_start_method" | "get_event_loop" | "new_event_loop" => Value::VALUE,
            _ => return self.stop_at_call(path),
        })
    }

    /// The arguments of a function in a tuple and a dict, as `Thread` takes them.
    pub fn packed(&self, all: Option<&Value>, named: Option<&Value>) -> Res<Given> {
        let mut given = Given::default();
        match all {
            None | Some(Value::None) => {}
            Some(Value::Tuple(all)) => given.all = all.to_vec(),
            Some(Value::Cell(cell)) if self.cells[*cell].fixed.is_some() => {
                given.all = self.cells[*cell].fixed.clone().unwrap_or_default();
            }
            Some(_) => return self.stop_at_call("args"),
        }
        match named {
            None | Some(Value::None) => {}
            Some(Value::Cell(cell)) if self.cells[*cell].key.is_none() => {
                given.named = self.cells[*cell].fields.clone().into_iter().collect();
            }
            Some(_) => return self.stop_at_call("kwargs"),
        }
        Ok(given)
    }

    /// Methods of what the standard library made.
    pub fn call_on_standard(
        &mut self,
        object: &Rc<Object>,
        name: &str,
        given: &Given,
    ) -> Res<Value> {
        let first = given.all.first().cloned().unwrap_or(Value::None);
        let group = match &*object.path {
            "re.Pattern" => "pattern",
            "hashlib" | "hmac" => {
                self.through(given, 2.0, Kind::Compute);
                return Ok(match name {
                    "update" => Value::None,
                    "copy" => Value::Object(object.clone()),
                    _ => Value::text(),
                });
            }
            _ => "pool",
        };
        let Some(given) = &self.fitting(group, name, given)? else {
            return self.stop_at_call(name);
        };
        let given_by = |item: Value| Given::of(item);
        Ok(match (&*object.path, name) {
            ("re.Pattern", _) => self.call_pattern(name, given)?,
            ("concurrent.Pool", "map" | "imap" | "imap_unordered" | "starmap") => {
                let items = given.all.get(1).cloned().unwrap_or(Value::None);
                let (size, item, over) = self.all_of(&items)?;
                let given = match (&item, name) {
                    (Value::Tuple(all), "starmap") => Given {
                        all: all.to_vec(),
                        ..Given::default()
                    },
                    (_, "starmap") => return self.stop_at_call(name),
                    (_, "map") if given.all.len() > 2 => {
                        let mut all = vec![item];
                        for more in &given.all[2..] {
                            all.push(match more {
                                Value::Number(_) => continue,
                                more => self.iterate(more)?.item,
                            });
                        }
                        Given {
                            all,
                            ..Given::default()
                        }
                    }
                    _ => given_by(item),
                };
                self.charge(Kind::Loops, &size.scaled(5e3 * NS), over.clone());
                let gives = self.each_call(&size, over.clone(), &first, &given)?;
                self.list(size, gives, over)
            }
            ("concurrent.Pool", "submit" | "apply" | "apply_async") => {
                let arguments = match name {
                    "submit" => given.skip(1),
                    _ => self.packed(given.named("args"), given.named("kwds"))?,
                };
                self.work(5e4 * NS);
                let gives = self.call(&first, arguments)?;
                match name {
                    "apply" => gives,
                    _ => made("concurrent.Future", vec![gives], Size::one()),
                }
            }
            ("concurrent.Pool", "shutdown" | "close" | "join" | "terminate") => Value::None,
            ("concurrent.Future", "result" | "get") => {
                object.parts.first().cloned().unwrap_or(Value::None)
            }
            ("concurrent.Future", "exception" | "done" | "cancel" | "wait" | "ready") => {
                Value::VALUE
            }
            _ => return self.stop_at_call(name),
        })
    }

    /// Calls something that a package made, such as `itemgetter(1)`.
    pub fn call_object(&mut self, object: &Rc<Object>, given: &Given) -> Res<Value> {
        let first = given.all.first().cloned().unwrap_or(Value::None);
        Ok(match &*object.path {
            "operator.itemgetter" | "operator.attrgetter" => {
                let is_item = &*object.path == "operator.itemgetter";
                let mut all = Vec::new();
                for part in &object.parts {
                    all.push(match (is_item, part.literal()) {
                        (true, _) => self.item(&first, &nothing(), part)?,
                        (false, Some(name)) => {
                            let name = name.to_owned();
                            self.attribute(&first, &name)?
                        }
                        (false, None) => Value::VALUE,
                    });
                }
                match all.len() {
                    1 => all.remove(0),
                    _ => Value::Tuple(all.into()),
                }
            }
            "collections.namedtuple" => {
                let named = given.named.iter().map(|(_, value)| value);
                match given.rest {
                    Some(_) => Value::ROW,
                    None => Value::Tuple(given.all.iter().chain(named).cloned().collect()),
                }
            }
            "numpy.vectorize" => {
                let shape = self.shape_of(&first).unwrap_or_default();
                let size = self.volume(&first);
                let function = object.parts.first().cloned().unwrap_or(Value::None);
                let mut all = vec![Value::VALUE];
                all.extend(given.all.iter().skip(1).map(|_| Value::VALUE));
                let given = Given {
                    all,
                    ..Given::default()
                };
                self.each_call(&size, None, &function, &given)?;
                super::arrays::array(shape)
            }
            "joblib.Parallel" => {
                let (size, item, over) = self.all_of(&first)?;
                self.list(size, item, over)
            }
            _ => {
                let path = object.path.clone();
                return self.call_unknown(&Value::Object(object.clone()), &path, given);
            }
        })
    }

    /// `x.name` for something that is neither of the code nor a package.
    pub fn member(&mut self, of: &Value, name: &str) -> Res<Value> {
        Ok(match of {
            Value::Frame(_) | Value::Series(_) => self.table_member(of, name),
            Value::Array(shape) => self.array_member(shape, name),
            Value::Method(method) => {
                let (inner, first) = &**method;
                if matches!(inner, Value::Object(object) if object.path.starts_with("matplotlib")) {
                    return self.member(inner, name);
                }
                Value::Method(Rc::new((inner.clone(), format!("{first}.{name}").into())))
            }
            Value::Path(content) => match name {
                "name" | "stem" | "suffix" => Value::text(),
                "parts" | "parents" | "suffixes" => {
                    self.list(Size::of(5.0), Value::Path(None), None)
                }
                "parent" => Value::Path(content.as_ref().filter(|one| one.is_folder).cloned()),
                "root" | "anchor" | "drive" => Value::text(),
                _ => method(of, name),
            },
            Value::File(content) => match name {
                "name" => Value::Path(content.clone()),
                "buffer" => of.clone(),
                "closed" | "mode" | "encoding" | "newlines" => Value::VALUE,
                _ => method(of, name),
            },
            Value::Object(object) => self.object_member(object, name),
            Value::Small(_) | Value::Number(_) | Value::Bool(_) | Value::Unset | Value::None => {
                Value::VALUE
            }
            Value::Tuple(_) if !matches!(name, "count" | "index") => {
                // One of the parts of a `namedtuple`.
                self.iterate(of)?.item
            }
            Value::Cell(cell) if name == "maxlen" => {
                let most = self.cells[*cell].most.clone();
                most.map_or(Value::None, Value::number)
            }
            Value::Class(_) | Value::Function(_) => Value::VALUE,
            _ => method(of, name),
        })
    }

    /// The lines of a file that `uses` names.
    pub fn listed(&self, path: &str) -> Option<Rc<Content>> {
        let path = path.trim_start_matches("./");
        let bytes = self.about.uses.get(path)?;
        Some(Rc::new(Content {
            lines: Size::of((*bytes as f64 / LINE).max(1.0)),
            columns: Size::of(5.0),
            is_folder: false,
            name: Some(Rc::from(path)),
        }))
    }
}

pub(super) fn method(of: &Value, name: &str) -> Value {
    Value::Method(Rc::new((of.clone(), Rc::from(name))))
}

/// For what is called without having been written that way.
pub(super) fn nothing() -> Expr {
    Expr {
        line: 0,
        is: E::None,
    }
}
