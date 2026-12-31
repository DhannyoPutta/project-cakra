//! What a run notes about each program: how long it worked, its memory and its
//! data. Nothing of this shows on a screen.

use std::sync::atomic::AtomicBool;
use std::time::Duration;

use cakrawala_engine::ledger::{Computer, Ended, Ledger, MadeOf, Measurement};
use cakrawala_engine::limits::Over;
use cakrawala_engine::project;
use cakrawala_engine::recipe::{self, Data};

mod common;

use common::{Demo, approved, cakrawala, duck, script};

/// Everything that is known about a step, the newest first.
fn measured(demo: &Demo, step: &str) -> Vec<Measurement> {
    let project = project::load(demo.folder.path()).expect("a valid project");
    let never = AtomicBool::new(false);
    let data = Data::look(&project, &demo.store, &duck(), &approved(), &never);
    let recipes = recipe::recipes(&project, &data, &demo.store).expect("recipes");
    let made_of = MadeOf::new(recipes[step].as_ref().expect("a recipe"));
    let computer = Computer::this(demo.home.path()).expect("computer");
    let ledger = Ledger::open(&demo.store).expect("ledger");
    let found = ledger.measurements(step, &made_of, &computer, usize::MAX);
    found.expect("read")
}

/// The only measurement of a step, after a run that went well.
fn only_one(demo: &Demo, step: &str) -> Measurement {
    let ended = cakrawala(demo, &["run"], "", true);
    assert_eq!(ended.code, Some(0), "{}", ended.errors);
    let mut found = measured(demo, step);
    assert_eq!(found.len(), 1, "{found:?}");
    found.remove(0)
}

/// Runs a script as the step `x`, without any input.
fn run_script(bash: &'static str, powershell: &'static str) -> Measurement {
    let step = script(bash, powershell);
    let nodes = format!("[nodes.x]\nrun = [{}]\ngives = \"txt\"\n", step.run);
    only_one(&Demo::new(&nodes, &[step.file]), "x")
}

fn seconds(time: Option<Duration>) -> f64 {
    time.expect("measured").as_secs_f64()
}

/// A child that works for one second, however busy the computer is.
const CHILD: (&str, &str) = (
    "python3 -c 'import time\nwhile time.process_time() < 1: pass'\necho ok\n",
    "pwsh -NoProfile -Command '$me = Get-Process -Id $PID; $end = $me.TotalProcessorTime.TotalSeconds + 1; \
     do { foreach ($i in 1..100000) { }; $me.Refresh() } while ($me.TotalProcessorTime.TotalSeconds -lt $end)'\n'ok'\n",
);

#[test]
fn work_in_a_child_that_has_ended_counts() {
    let found = run_script(CHILD.0, CHILD.1);
    // PowerShell itself needs up to a second for each start.
    let most = if cfg!(windows) { 4.0 } else { 1.4 };
    let worked = seconds(found.processor);
    assert!((0.9..most).contains(&worked), "{found:?}");
    assert!(seconds(found.took) >= 0.9, "{found:?}");
    assert_eq!(found.starting, None);
}

/// Nobody waits for it, so the program that started it does not know its time.
#[test]
fn work_in_a_child_that_was_left_behind_counts() {
    let found = run_script(
        "(python3 -c 'import time\nwhile time.process_time() < 1: pass\ntime.sleep(9)' &)\nsleep 2.5\necho ok\n",
        "Start-Process pwsh -NoNewWindow -ArgumentList '-NoProfile', '-Command', \
         '$me = Get-Process -Id $PID; do { foreach ($i in 1..100000) { }; $me.Refresh() } \
         while ($me.TotalProcessorTime.TotalSeconds -lt 1); Start-Sleep 9'\nStart-Sleep 5\n'ok'\n",
    );
    let worked = seconds(found.processor);
    assert!((0.8..4.0).contains(&worked), "{found:?}");
}

#[test]
fn waiting_is_not_work_and_memory_is_seen() {
    let found = run_script(
        "python3 -c 'import time\nx = b\"1\" * 300_000_000\ntime.sleep(1.5)'\necho ok\n",
        "$x = [byte[]]::new(300000000); for ($i = 0; $i -lt $x.Length; $i += 4096) { $x[$i] = 1 }\nStart-Sleep 3\n'ok'\n",
    );
    let (worked, took) = (seconds(found.processor), seconds(found.took));
    assert!(took >= 1.5 && worked < took - 1.0, "{found:?}");
    let memory = found.memory.expect("measured");
    assert!((300_000_000..700_000_000).contains(&memory), "{found:?}");
}

/// Python itself starts, loads a package that takes a while, and then works.
#[test]
fn starting_python_is_known_apart() {
    let demo = Demo::new(
        "[nodes.t]\ncode = \"t.sql\"\n[nodes.x]\ncode = \"x.py\"\ninputs = [\"t\"]\ngives = \"parquet\"\n",
        &[
            (
                "t.sql",
                "SELECT i, i * 2 AS b, 'x' AS c FROM range(1234) _(i)",
            ),
            (
                "x.py",
                "import time\n\
                 def work(seconds):\n\
                 \x20   end = time.process_time() + seconds\n\
                 \x20   while time.process_time() < end: pass\n\
                 work(1)\n\
                 def run(t):\n\
                 \x20   work(0.5)\n\
                 \x20   return t.head(7)\n",
            ),
            ("pyproject.toml", include_str!("python/pyproject.toml")),
            ("uv.lock", include_str!("python/uv.lock")),
        ],
    );
    let found = only_one(&demo, "x");
    assert!(seconds(found.starting) >= 1.0, "{found:?}");
    let own = seconds(found.processor) - seconds(found.starting);
    // With the package it would be 1.5 or more.
    assert!((0.5..1.5).contains(&own), "{found:?}");
    assert!(seconds(found.took) >= 0.5, "{found:?}");
    assert_eq!(
        (found.rows_in, found.values_in),
        (Some(1234), Some(3 * 1234))
    );
    assert_eq!(found.rows_out, Some(7));
    assert!(
        found.bytes_in > Some(0) && found.bytes_out > Some(0),
        "{found:?}"
    );
}

/// A thread of the step goes on while something else is loaded.
#[test]
fn work_in_a_thread_during_an_import_is_work() {
    let demo = Demo::new(
        "[nodes.x]\ncode = \"x.py\"\nuses = [\"slow.py\"]\ngives = \"value\"\n",
        &[
            (
                "x.py",
                "import threading, time\n\
                 def work():\n\
                 \x20   end = time.thread_time() + 1.5\n\
                 \x20   while time.thread_time() < end: pass\n\
                 def run():\n\
                 \x20   one = threading.Thread(target=work)\n\
                 \x20   one.start()\n\
                 \x20   import slow\n\
                 \x20   one.join()\n\
                 \x20   return 1\n",
            ),
            (
                "slow.py",
                "import time\n\
                 end = time.thread_time() + 1\n\
                 while time.thread_time() < end: pass\n",
            ),
            ("pyproject.toml", include_str!("python/pyproject.toml")),
            ("uv.lock", include_str!("python/uv.lock")),
        ],
    );
    let found = only_one(&demo, "x");
    let own = seconds(found.processor) - seconds(found.starting);
    // The thread alone. Counted wrongly, one second or so would be missing.
    assert!((1.4..2.3).contains(&own), "{found:?}");
}

/// WSL does that every half a minute, by up to a second. Here the step does it, because the
/// clock belongs to the whole computer.
#[test]
fn a_clock_that_is_set_back_does_not_shorten_a_step() {
    let demo = Demo::new(
        "[nodes.x]\ncode = \"x.py\"\ngives = \"value\"\n",
        &[
            (
                "x.py",
                "import time\n\
                 right = time.time\n\
                 time.time = lambda: right() + 0.8\n\
                 time.sleep(3)\n\
                 def run():\n\
                 \x20   time.time = right\n\
                 \x20   time.sleep(1)\n\
                 \x20   return 1\n",
            ),
            ("pyproject.toml", include_str!("python/pyproject.toml")),
            ("uv.lock", include_str!("python/uv.lock")),
        ],
    );
    let took = seconds(only_one(&demo, "x").took);
    // With what comes before the function, it would be 4 or more. It would be 0.2 if the clock
    // counted, and a busy computer takes a little off.
    assert!((0.5..3.0).contains(&took), "{took}");
}

/// Many people import a package only where they need it.
#[test]
fn loading_inside_the_function_is_known_apart() {
    let slow = "import time\n\
         end = time.process_time() + 1\n\
         while time.process_time() < end: pass\n";
    // SciPy does this for its sums.
    let threads = "import threading, time\n\
         def work():\n\
         \x20   end = time.thread_time() + 1\n\
         \x20   while time.thread_time() < end: pass\n\
         one = threading.Thread(target=work)\n\
         one.start()\n\
         one.join()\n";
    let demo = Demo::new(
        "[nodes.x]\ncode = \"x.py\"\nuses = [\"slow.py\", \"other\"]\ngives = \"value\"\n",
        &[
            (
                "x.py",
                "import time\n\
                 def run():\n\
                 \x20   import slow\n\
                 \x20   for _ in range(1000): import slow\n\
                 \x20   from other import part\n\
                 \x20   end = time.process_time() + 0.5\n\
                 \x20   while time.process_time() < end: pass\n\
                 \x20   try: import missing\n\
                 \x20   except ImportError: return 1\n",
            ),
            ("slow.py", slow),
            ("other/__init__.py", ""),
            ("other/part.py", threads),
            ("pyproject.toml", include_str!("python/pyproject.toml")),
            ("uv.lock", include_str!("python/uv.lock")),
        ],
    );
    let found = only_one(&demo, "x");
    assert!(seconds(found.starting) >= 2.0, "{found:?}");
    // It has no tables, so none of that was reading.
    assert!(seconds(found.reading) < 0.5, "{found:?}");
    // With one of the two it would be 1.5 or more.
    let own = seconds(found.processor) - seconds(found.starting);
    assert!((0.4..1.4).contains(&own), "{found:?}");
    // Otherwise it would look like waiting. A busy computer takes longer for all of it.
    let took = seconds(found.took);
    assert!(
        took >= 0.4 && took + 1.5 < 2.0 * seconds(found.processor),
        "{found:?}"
    );
}

/// Packages can look at who imports them, and a warning names the line that does.
#[test]
fn a_package_that_is_loaded_sees_nothing_of_us() {
    let looks = "import sys, warnings\n\
         files, frame = [], sys._getframe(1)\n\
         while frame.f_code.co_filename.startswith('<frozen importlib'): frame = frame.f_back\n\
         caller = frame.f_globals['__name__'] + ' ' + str(frame.f_lineno)\n\
         frame = sys._getframe(1)\n\
         while frame.f_globals['__name__'] != 'x':\n\
         \x20   files.append(frame.f_code.co_filename)\n\
         \x20   frame = frame.f_back\n\
         warnings.warn('old', DeprecationWarning, stacklevel=2)\n";
    let demo = Demo::new(
        "[nodes.x]\ncode = \"x.py\"\nuses = [\"looks.py\"]\ngives = \"value\"\n",
        &[
            (
                "x.py",
                "import builtins, sys, warnings\n\
                 def run():\n\
                 \x20   with warnings.catch_warnings(record=True) as all:\n\
                 \x20       warnings.simplefilter('always')\n\
                 \x20       import looks\n\
                 \x20   ours = [file for file in looks.files if 'importlib' not in file]\n\
                 \x20   line = all[0].filename.replace('\\\\', '/').split('/')[-1] + ':' + str(all[0].lineno)\n\
                 \x20   is_new = type(builtins.__import__).__name__ != 'builtin_function_or_method'\n\
                 \x20   spec = type(looks.__spec__).__qualname__\n\
                 \x20   found = f'{looks.caller} {line} {ours} {is_new} {spec}'\n\
                 \x20   assert found == 'x 5 x.py:5 [] False ModuleSpec', found\n\
                 \x20   return 1\n",
            ),
            ("looks.py", looks),
            ("pyproject.toml", include_str!("python/pyproject.toml")),
            ("uv.lock", include_str!("python/uv.lock")),
        ],
    );
    only_one(&demo, "x");
}

/// Tools that watch code, such as `slipcover`, put a finder before all others and ask those
/// themselves. It can be there before ours or come after it, and is asked once either way.
#[test]
fn a_finder_that_asks_all_others_works_as_without_us() {
    let code = "import sys
asked = []
class Asks:
    def find_spec(self, name, path=None, target=None):
        asked.append(name)
        for one in sys.meta_path:
            if one is not self and (spec := one.find_spec(name, path, target)):
                return spec
class Copied(Asks):
    def __init__(self):
        self.all = sys.meta_path.copy()
    def find_spec(self, name, path=None, target=None):
        asked.append(name)
        found = (one.find_spec(name, path, target) for one in self.all)
        return next((spec for spec in found if spec), None)
sys.meta_path.insert(0, Asks())
def run():
    import first
    assert asked.count('first') == 1, asked
    sys.meta_path[:] = [one for one in sys.meta_path if type(one) is not Asks]
    for finder in Asks, Copied:
        asked.clear()
        sys.meta_path.insert(0, finder())
        import second
        assert asked == ['second'], asked
        del sys.modules['second'], sys.meta_path[0]
    try:
        import missing
    except ModuleNotFoundError as error:
        assert str(error) == \"No module named 'missing'\"
    return 1
";
    let demo = Demo::new(
        "[nodes.x]\ncode = \"x.py\"\nuses = [\"first.py\", \"second.py\"]\ngives = \"value\"\n",
        &[
            ("x.py", code),
            ("first.py", ""),
            ("second.py", ""),
            ("pyproject.toml", include_str!("python/pyproject.toml")),
            ("uv.lock", include_str!("python/uv.lock")),
        ],
    );
    only_one(&demo, "x");
}

/// With many packages, Python takes a while to end. Whatever the step left running is
/// its work all the same.
#[test]
fn ending_python_is_known_apart() {
    let code = |loading: &str, ending: &str| {
        format!(
            "import atexit, time\n\
             def work(seconds):\n\
             \x20   end = time.process_time() + seconds\n\
             \x20   while time.process_time() < end: pass\n\
             work({loading})\n\
             atexit.register(work, {ending})\n\
             def run():\n\
             \x20   return 1\n"
        )
    };
    let own = |loading: &str, ending: &str| {
        let demo = Demo::new(
            "[nodes.x]\ncode = \"x.py\"\ngives = \"value\"\n",
            &[
                ("x.py", &code(loading, ending)),
                ("pyproject.toml", include_str!("python/pyproject.toml")),
                ("uv.lock", include_str!("python/uv.lock")),
            ],
        );
        let found = only_one(&demo, "x");
        seconds(found.processor) - seconds(found.starting)
    };
    let own = [own("1.5", "1"), own("0", "3")];
    assert!(own[0] < 0.5 && own[1] > 1.0, "{own:?}");
}

/// The same for the time that passes. Otherwise a small step seems to have waited for
/// something. What a step leaves running for longer than starting took is no ending.
#[test]
fn waiting_for_python_to_end_is_known_apart() {
    let took = |code: &str| {
        let demo = Demo::new(
            "[nodes.x]\ncode = \"x.py\"\nuses = [\"late.py\"]\ngives = \"value\"\n",
            &[
                ("x.py", code),
                (
                    "late.py",
                    "import time\n\
                     end = time.process_time() + 0.1\n\
                     while time.process_time() < end: pass\n",
                ),
                ("pyproject.toml", include_str!("python/pyproject.toml")),
                ("uv.lock", include_str!("python/uv.lock")),
            ],
        );
        seconds(only_one(&demo, "x").took)
    };
    let ending = took(
        "import atexit, time\n\
         time.sleep(3)\n\
         def end():\n\
         \x20   import late\n\
         \x20   time.sleep(2)\n\
         atexit.register(end)\n\
         def run():\n\
         \x20   time.sleep(0.5)\n\
         \x20   return 1\n",
    );
    // It would be 2.5 or more. A busy computer takes a little off, or adds some.
    assert!((0.1..2.0).contains(&ending), "{ending}");
    let left = took(
        "import threading, time\n\
         def run():\n\
         \x20   threading.Thread(target=time.sleep, args=[10]).start()\n\
         \x20   return 1\n",
    );
    assert!(left > 3.0, "{left}");
}

/// Some packages start other programs while they load, as matplotlib does to list the
/// fonts. Windows does not tell Python about the time of those.
#[cfg(unix)]
#[test]
fn programs_that_a_package_starts_while_it_loads_are_known_apart() {
    let demo = Demo::new(
        "[nodes.x]\ncode = \"x.py\"\ngives = \"value\"\n",
        &[
            (
                "x.py",
                "import subprocess, sys\n\
                 work = 'import time\\nwhile time.process_time() < 1: pass'\n\
                 subprocess.run([sys.executable, '-c', work], check=True)\n\
                 def run():\n\
                 \x20   return 1\n",
            ),
            ("pyproject.toml", include_str!("python/pyproject.toml")),
            ("uv.lock", include_str!("python/uv.lock")),
        ],
    );
    let found = only_one(&demo, "x");
    assert!(seconds(found.starting) >= 1.0, "{found:?}");
    let own = seconds(found.processor) - seconds(found.starting);
    assert!(own < 0.5, "{found:?}");
}

/// Of the other files nothing is known, because they did not run.
#[test]
fn each_file_is_measured_by_itself() {
    let step = script("cat \"$1\"\n", "Get-Content $args[0]\n");
    let nodes = format!(
        "[nodes.many]\ndata = \"many\"\n[nodes.x]\nrun = [{}, \"{{many}}\"]\n\
         inputs = [\"many\"]\nfor_each = \"many\"\ngives = \"txt\"\n",
        step.run
    );
    let demo = Demo::new(&nodes, &[step.file, ("many/a", "1"), ("many/b", "22")]);
    let sizes = || {
        let ended = cakrawala(&demo, &["run"], "", true);
        assert_eq!(ended.code, Some(0), "{}", ended.errors);
        let found = measured(&demo, "x");
        let mut sizes: Vec<_> = found.iter().map(|one| one.bytes_in).collect();
        assert!(found.iter().all(|one| one.file.is_some()), "{found:?}");
        sizes.sort_unstable();
        sizes
    };
    assert_eq!(sizes(), [Some(1), Some(2)]);
    demo.write("many/c", "333");
    assert_eq!(sizes(), [Some(1), Some(2), Some(3)]);
}

#[test]
fn a_step_that_fails_or_goes_too_far_is_measured_too() {
    let step = script(
        "[ -z \"$1\" ] && exit 3\npython3 -c 'while True: pass'\n",
        "if (!$args) { exit 3 }\nwhile ($true) { }\n",
    );
    let nodes = format!(
        "[nodes.x]\nrun = [{0}]\ngives = \"txt\"\n\
         [nodes.y]\nrun = [{0}, \"y\"]\ngives = \"txt\"\nlimits = {{ time = \"2 s\" }}\n",
        step.run
    );
    let demo = Demo::new(&nodes, &[step.file]);
    assert_eq!(cakrawala(&demo, &["run"], "", true).code, Some(1));
    assert_eq!(measured(&demo, "x")[0].ended, Ended::Failed);
    let over = &measured(&demo, "y")[0];
    assert!(matches!(over.ended, Ended::Over(Over::Time(_))), "{over:?}");
    // It is only seen from outside, while it still runs.
    assert!(cfg!(windows) || seconds(over.processor) > 0.1, "{over:?}");
}

/// The ledger can be damaged by a stranger, or by a disk that is full.
#[test]
fn a_measurement_that_cannot_be_written_does_no_harm() {
    let step = script("echo ok\n", "'ok'\n");
    let nodes = format!("[nodes.x]\nrun = [{}]\ngives = \"txt\"\n", step.run);
    let demo = Demo::new(&nodes, &[step.file]);
    // Something is where the speed of this computer should be.
    std::fs::create_dir(demo.home.path().join("speed")).expect("create");
    let ended = cakrawala(&demo, &["run"], "", true);
    assert_eq!(ended.code, Some(0), "{}", ended.errors);
    assert!(!ended.errors.contains("ledger"), "{}", ended.errors);
    assert_eq!(measured(&demo, "x"), []);
    let ledger = Ledger::open(&demo.store).expect("ledger");
    assert!(ledger.last_run("x").expect("read").is_some());

    // The same where the code of this computer should be.
    let demo = Demo::new(&nodes, &[step.file]);
    common::approve(&demo);
    std::fs::create_dir(demo.home.path().join("computer")).expect("create");
    let ended = cakrawala(&demo, &["run"], "", false);
    assert_eq!(ended.code, Some(0), "{}", ended.errors);
}
