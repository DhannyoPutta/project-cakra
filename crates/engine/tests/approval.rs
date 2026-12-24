//! When a project has to ask before it runs.

use cakrawala_engine::approval::{Approvals, Question};
use cakrawala_engine::database::logins::Logins;
use cakrawala_engine::database::{Brand, Login, Password};
use cakrawala_engine::permission::{Asked, Permission};
use cakrawala_engine::project::{self, Given, Project, Replaced};

const SQL: &str = "[nodes.x]\ncode = \"x.sql\"\ninputs = [\"a\"]\n";
const PROGRAM: &str = "[nodes.x]\nrun = [\"echo\", \"{word}\"]\nsettings = { word = \"hi\" }\ngives = \"txt\"\nafter = [\"a\"]\n";

struct Demo {
    folder: tempfile::TempDir,
}

impl Demo {
    /// `project/` is the project, and `home/` belongs to the user.
    fn new(nodes: &str) -> Self {
        let demo = Self {
            folder: tempfile::tempdir().expect("folder"),
        };
        demo.write("outside.csv", "a\n1\n");
        demo.fill(nodes);
        demo
    }

    fn fill(&self, nodes: &str) {
        let start = "[project]\nname = \"demo\"\nformat = 1\n";
        self.write("project/cakrawala.toml", &format!("{start}{nodes}"));
        self.write("project/a.csv", "a\n1\n");
        self.write("project/data/b.csv", "a\n1\n");
        self.write("project/x.sql", "SELECT a FROM a");
    }

    fn write(&self, path: &str, content: &str) {
        let path = self.folder.path().join(path);
        std::fs::create_dir_all(path.parent().expect("parent")).expect("create");
        std::fs::write(path, content).expect("write");
    }

    fn load(&self, replaced: &Replaced) -> Project {
        project::load_with(&self.folder.path().join("project"), replaced).expect("valid")
    }

    fn approvals(&self) -> Approvals {
        Approvals::new(&self.folder.path().join("home"))
    }

    /// Says yes to all that `cakrawala approve` shows.
    fn allow(&self, project: &Project, has_sandbox: bool) -> std::io::Result<()> {
        match self.approvals().question(project, has_sandbox)? {
            Some(question) => self.approvals().allow(&question).map(|_| ()),
            None => Ok(()),
        }
    }

    fn asks(&self) -> Option<Question> {
        self.asks_with(&Replaced::new())
    }

    fn asks_with(&self, replaced: &Replaced) -> Option<Question> {
        let checked = self.approvals().check(&self.load(replaced), true);
        checked.expect("readable").err()
    }
}

fn data(location: &str) -> String {
    format!("[nodes.a]\ndata = \"{location}\"\n")
}

fn wants(question: Option<Question>) -> Vec<String> {
    let wants = question.map(|question| question.wants).unwrap_or_default();
    wants.into_iter().map(|want| want.what).collect()
}

#[test]
fn a_project_that_stays_in_its_folder_does_not_ask() {
    for location in ["a.csv", "data/../a.csv", "https://example.com/a.csv"] {
        let demo = Demo::new(&(data(location) + SQL));
        assert_eq!(wants(demo.asks()), Vec::<String>::new(), "{location}");
    }
}

#[test]
fn data_outside_the_folder_is_asked_about() {
    let demo = Demo::new(&(data("../outside.csv") + SQL));
    let asked = wants(demo.asks());
    assert!(
        asked[0].ends_with("outside.csv, which is outside the project"),
        "{asked:?}"
    );
}

#[cfg(unix)]
#[test]
fn a_link_out_of_the_folder_is_asked_about() {
    let demo = Demo::new(
        &(data("data/")
            + "[nodes.x]\nrun = [\"ls\", \"{a}\"]\ninputs = [\"a\"]\ngives = \"txt\"\n"),
    );
    let from = demo.folder.path().join("outside.csv");
    std::os::unix::fs::symlink(from, demo.folder.path().join("project/data/c.csv")).expect("link");
    let asked = wants(demo.asks());
    assert!(
        asked[0].ends_with("outside.csv, which is outside the project"),
        "{asked:?}"
    );
}

#[test]
fn programs_are_shown_with_their_settings() {
    let question = Demo::new(&(data("a.csv") + PROGRAM)).asks().expect("asks");
    assert!(question.runs_programs());
    let want = &question.wants[0];
    assert_eq!(want.arguments, ["echo", "{word}"]);
    assert_eq!(want.settings, [("word".to_owned(), "hi".to_owned())]);
}

#[test]
fn mixing_local_and_web_data_is_asked_about() {
    let web = "[nodes.b]\ndata = \"https://example.com/b.csv\"\n";
    let demo = Demo::new(&(data("a.csv") + web + SQL));
    let asked = wants(demo.asks());
    assert!(
        asked[0].starts_with("read https://example.com/b.csv together"),
        "{asked:?}"
    );
}

#[test]
fn data_the_user_gives_is_only_asked_about_next_to_the_web() {
    let give = |demo: &Demo| {
        Replaced::from([(
            "a".to_owned(),
            Given::File(demo.folder.path().join("outside.csv")),
        )])
    };
    let demo = Demo::new(&(data("a.csv") + SQL));
    assert_eq!(wants(demo.asks_with(&give(&demo))), Vec::<String>::new());

    let web = "[nodes.b]\ndata = \"https://example.com/b.csv\"\n";
    let demo = Demo::new(&(data("a.csv") + web + SQL));
    assert_eq!(wants(demo.asks_with(&give(&demo))).len(), 1);

    // `cakrawala approve` has to offer this too, or a pipe could never run.
    let demo = Demo::new(&(data("https://example.com/a.csv") + SQL));
    assert_eq!(wants(demo.asks()), Vec::<String>::new());
    let project = demo.load(&Replaced::new());
    assert!(
        demo.approvals()
            .question(&project, true)
            .expect("readable")
            .is_some()
    );
}

/// One of them can be a server that only this computer can reach, also
/// through a redirect.
#[test]
fn reading_several_files_from_the_web_is_asked_about() {
    let web = "[nodes.b]\ndata = \"https://example.com/b.csv\"\n";
    let demo = Demo::new(&(data("https://example.com/a.csv") + web + SQL));
    let asked = wants(demo.asks());
    assert_eq!(asked.len(), 2);
    assert!(
        asked[0].starts_with("read https://example.com/a.csv together with other data"),
        "{asked:?}"
    );
}

#[test]
fn yes_counts_for_later_changes_but_not_for_another_project() {
    let demo = Demo::new(&(data("a.csv") + PROGRAM));
    let project = demo.load(&Replaced::new());
    demo.allow(&project, true).expect("saved");
    assert!(demo.asks().is_none());
    // Its programs can change, but not what they reach.
    demo.fill(&(data("a.csv") + PROGRAM).replace("echo", "printf"));
    assert!(demo.asks().is_none());
    demo.fill(&(data("../outside.csv") + PROGRAM));
    assert_eq!(wants(demo.asks()).len(), 1);

    let folder = demo.folder.path().join("project");
    std::fs::remove_dir_all(&folder).expect("delete");
    demo.fill(&(data("a.csv") + PROGRAM));
    assert!(demo.asks().is_some());
    // Not even if it brings a code of its own.
    for code in ["", "0123"] {
        demo.write("project/.cakrawala/id", code);
        assert!(demo.asks().is_some());
    }
}

#[test]
fn other_data_needs_a_data_node_and_a_file() {
    let demo = Demo::new(&(data("a.csv") + SQL));
    let try_with = |node: &str, file: &str| {
        let replaced = Replaced::from([(node.to_owned(), Given::File(file.into()))]);
        let problems = project::load_with(&demo.folder.path().join("project"), &replaced);
        problems.expect_err("a problem")[0].to_string()
    };
    assert_eq!(
        try_with("x", "."),
        "--in x: there is no such data node; there is `a`"
    );
    assert_eq!(
        try_with("a", "gone.csv"),
        "--in a: there is no file or folder `gone.csv`"
    );
}

/// Every one of them, in the order of their names.
#[cfg(unix)]
#[test]
fn no_file_outside_the_folder_hides_behind_another() {
    use std::os::unix::fs::symlink;
    let demo = Demo::new(&(data("data/") + PROGRAM));
    let base = demo.folder.path().canonicalize().expect("real");
    for name in ["harmless", "in/private", "shared/own"] {
        demo.write(&format!("{name}.csv"), "a\n1\n");
    }
    let link = |to: &str, from: &str| symlink(base.join(to), base.join(from)).expect("link");
    std::fs::create_dir(base.join("project/data/deep")).expect("create");
    link("harmless.csv", "project/data/a.csv");
    link("in/private.csv", "project/data/deep/z.csv");
    link("harmless.csv", "project/data/y.csv");
    link("project/a.csv", "project/data/own.csv");
    let place = |name: &str| base.join(name);
    let shown = |name: &str| {
        let place = place(name);
        format!("read {}, which is outside the project", place.display())
    };
    let found = |names: &[&str]| {
        let shown = names.iter().map(|name| shown(name));
        let shown: Vec<String> = shown.chain(["run a program".to_owned()]).collect();
        assert_eq!(wants(demo.asks()), shown);
        let news = news(&demo, &demo.load(&Replaced::new()));
        let news: Vec<_> = news.into_iter().map(|asked| asked.permission).collect();
        let written = demo.load(&Replaced::new());
        let written = written.nodes.iter().find_map(|node| match &node.kind {
            project::Kind::Data(location) => Some(location.clone()),
            _ => None,
        });
        let expected = names.iter().map(|name| Permission::Data {
            written: written.clone().expect("data"),
            real: place(name),
        });
        assert_eq!(news, expected.collect::<Vec<_>>());
    };
    found(&["harmless.csv", "in/private.csv"]);

    // A folder that is outside itself can lead somewhere else again.
    link("in/private.csv", "shared/z.csv");
    link("shared/own.csv", "shared/same.csv");
    demo.fill(&(data("../shared/") + PROGRAM));
    found(&["shared", "in/private.csv"]);

    // The question has shown them, so a yes covers them. Another place is news.
    let project = demo.load(&Replaced::new());
    demo.allow(&project, true).expect("saved");
    assert_eq!(news(&demo, &project), []);
    link("harmless.csv", "shared/more.csv");
    assert_eq!(news(&demo, &project).len(), 1);
    demo.allow(&project, true).expect("saved");
    assert_eq!(news(&demo, &project), []);
}

/// It could be listed later, and then lead to something that nobody was asked about.
#[cfg(unix)]
#[test]
fn a_folder_that_cannot_be_listed_stops_the_question() {
    use std::os::unix::fs::symlink;
    let demo = Demo::new(&(data("data/") + PROGRAM));
    symlink(
        demo.folder.path().join("outside.csv"),
        demo.folder.path().join("project/data/c.csv"),
    )
    .expect("link");
    let link = demo.folder.path().join("project/data/z");
    for (to, reason) in [
        // The yes makes this one.
        ("../.cakrawala/id", "No such file"),
        ("../..", "is a link to a folder"),
    ] {
        let _ = std::fs::remove_file(&link);
        symlink(to, &link).expect("link");
        let project = demo.load(&Replaced::new());
        let approvals = demo.approvals();
        let shown = [
            approvals.check(&project, true).err(),
            approvals.question(&project, true).err(),
            demo.allow(&project, true).err(),
            demo.allow(&project, true).err(),
        ];
        for error in shown {
            let error = error.expect("an error").to_string();
            assert!(error.contains("`data/`"), "{error}");
            assert!(error.contains(&link.display().to_string()), "{error}");
            assert!(error.contains(reason), "{error}");
        }
        assert!(!approvals.is_approved(&project, true).expect("readable"));
    }

    // Also in a project that the user knows, because it could lead to something new.
    std::fs::remove_file(&link).expect("delete");
    let project = demo.load(&Replaced::new());
    demo.allow(&project, true).expect("saved");
    symlink("../..", &link).expect("link");
    let error = demo
        .approvals()
        .check(&project, true)
        .expect_err("an error");
    assert!(
        error.to_string().contains("is a link to a folder"),
        "{error}"
    );
}

/// The project does not say which server that is, so the question does.
#[test]
fn each_new_server_or_user_of_a_database_is_asked_about() {
    let shop = "[connections.shop]\ntype = \"clickhouse\"\n\
                [nodes.sales]\ncode = \"x.sql\"\nconnection = \"shop\"\n";
    let demo = Demo::new(shop);
    demo.write("project/x.sql", "SELECT 1 AS n");
    let logins = Logins::new(&demo.folder.path().join("home"));
    let sign_in = |server: &str, user: &str, password: &str| {
        let login = Login {
            brand: Brand::ClickHouse,
            address: format!("https://{server}"),
            database: "shop".to_owned(),
            user: user.to_owned(),
            password: Password::new(password),
            limits: Default::default(),
        };
        logins.set("shop", &login).expect("saved");
    };
    let asks = || {
        let mut project = demo.load(&Replaced::new());
        project.use_logins(&logins);
        let question = demo
            .approvals()
            .check(&project, true)
            .expect("readable")
            .err();
        (wants(question), project)
    };

    // Without a login, nobody can be asked for data.
    let (found, project) = asks();
    assert_eq!(found, Vec::<String>::new());
    assert_eq!(project.missing_logins(&[]).len(), 1);

    sign_in("db.example.com:8443", "sari", "one");
    let (found, project) = asks();
    let first = "ask ClickHouse at db.example.com:8443, as sari";
    assert_eq!(found, [first]);
    demo.allow(&project, true).expect("saved");
    assert_eq!(asks().0, Vec::<String>::new());
    assert!(
        demo.approvals()
            .is_approved(&project, true)
            .expect("readable")
    );

    // The same user of the same server sees the same data.
    sign_in("db.example.com:8443", "sari", "two");
    assert_eq!(asks().0, Vec::<String>::new());

    sign_in("db.example.com:8443", "budi", "two");
    let (found, project) = asks();
    assert_eq!(found, ["ask ClickHouse at db.example.com:8443, as budi"]);
    assert!(
        !demo
            .approvals()
            .is_approved(&project, true)
            .expect("readable")
    );
    sign_in("other.example.com:8443", "sari", "two");
    assert_eq!(
        asks().0,
        ["ask ClickHouse at other.example.com:8443, as sari"]
    );

    // What was allowed before is not asked about again.
    demo.fill(&format!("{shop}{}", data("a.csv") + PROGRAM));
    demo.write("project/x.sql", "SELECT 1 AS n");
    assert_eq!(
        asks().0,
        ["ask ClickHouse at other.example.com:8443, as sari"]
    );
}

const PLAIN: &str = "[nodes.x]\nrun = [\"echo\"]\ngives = \"txt\"\n";

/// A project with one program `x` that asks for these.
fn allowing(demo: &Demo, words: &str) -> Project {
    demo.fill(&format!("{PLAIN}allow = [{words}]\n"));
    demo.load(&Replaced::new())
}

/// What the question shows of a step again, if anything about it is new.
fn news(demo: &Demo, project: &Project) -> Vec<Asked> {
    let question = demo.approvals().check(project, true).expect("readable");
    let wants = question.err().map(|question| question.wants);
    let wants = wants.into_iter().flatten().map(|want| {
        let asks = want.asks.into_iter();
        asks.map(move |permission| Asked {
            step: want.node.clone(),
            permission,
        })
    });
    wants.flatten().collect()
}

fn asked(permission: Permission) -> Asked {
    let step = "x".to_owned();
    Asked { step, permission }
}

#[test]
fn only_what_a_project_newly_asks_for_is_news() {
    let demo = Demo::new(PLAIN);
    let project = allowing(&demo, "\"network\"");
    assert_eq!(news(&demo, &project), [asked(Permission::Network)]);
    demo.allow(&project, true).expect("saved");
    assert_eq!(news(&demo, &project), []);

    let project = allowing(&demo, "\"gpu\", \"network\"");
    let both = [Permission::Network, Permission::Gpu];
    assert_eq!(news(&demo, &project), both.map(asked));
    let project = allowing(&demo, "\"everything\"");
    assert_eq!(news(&demo, &project), [asked(Permission::Everything)]);
    // Who may do everything may do this too.
    demo.allow(&project, true).expect("saved");
    let project = allowing(&demo, "\"gpu\", \"/\"");
    assert_eq!(news(&demo, &project), []);
    // But only this step.
    demo.fill(&format!(
        "{PLAIN}[nodes.y]\nrun = [\"echo\"]\ngives = \"txt\"\nallow = [\"gpu\"]\n"
    ));
    let step = "y".to_owned();
    let permission = Permission::Gpu;
    let project = demo.load(&Replaced::new());
    assert_eq!(news(&demo, &project), [Asked { step, permission }]);
}

#[cfg(unix)]
#[test]
fn a_folder_is_known_by_where_it_really_is() {
    let demo = Demo::new(PLAIN);
    demo.write("one/in/a.csv", "a\n1\n");
    demo.write("one\nallow/a.csv", "a\n1\n");
    demo.write("two/a.csv", "a\n1\n");
    let base = demo.folder.path().canonicalize().expect("real");
    let folder = |name: &str| format!("{:?}", base.join(name));
    let link = |to: &str| {
        let _ = std::fs::remove_file(base.join("link"));
        std::os::unix::fs::symlink(base.join(to), base.join("link")).expect("link");
    };
    link("one");
    let project = allowing(&demo, &folder("link"));
    let permission = Permission::Read {
        written: base.join("link").display().to_string(),
        real: base.join("one"),
    };
    assert_eq!(news(&demo, &project), [asked(permission)]);
    demo.allow(&project, true).expect("saved");
    // The same place by another name, and something in it.
    for same in ["link", "one", "one/in", "link/in/a.csv"] {
        let project = allowing(&demo, &folder(same));
        assert_eq!(news(&demo, &project), [], "{same}");
    }
    for other in ["two", "one\nallow", "", "one/none"] {
        let project = allowing(&demo, &folder(other));
        let expected = usize::from(other != "one/none");
        assert_eq!(news(&demo, &project).len(), expected, "{other}");
    }
    link("two");
    let project = allowing(&demo, &folder("link"));
    assert_eq!(news(&demo, &project).len(), 1);
}

/// A yes to programs that only see their own files is none to the same ones without that.
#[test]
fn a_sandbox_that_is_gone_is_news_for_programs() {
    let demo = Demo::new(PLAIN);
    let approvals = demo.approvals();
    let asks = |project: &Project, has_sandbox| {
        let checked = approvals.check(project, has_sandbox).expect("readable");
        checked.err().map(|question| question.has_sandbox)
    };
    let project = allowing(&demo, "");
    demo.allow(&project, true).expect("saved");
    assert_eq!(asks(&project, true), None);
    assert_eq!(asks(&project, false), Some(false));
    assert!(!approvals.is_approved(&project, false).expect("readable"));
    // The other way round, the user agreed to more.
    demo.allow(&project, false).expect("saved");
    assert_eq!((asks(&project, false), asks(&project, true)), (None, None));

    demo.allow(&project, true).expect("saved");
    demo.fill(&(data("a.csv") + SQL));
    assert_eq!(asks(&demo.load(&Replaced::new()), false), None);
}

/// A server that only hears of more files learns nothing new. Another one does.
#[test]
fn another_server_is_news() {
    let web = |address: &str| {
        let node = format!("[nodes.b]\ndata = \"{address}\"\n");
        data("a.csv") + &node + SQL
    };
    let demo = Demo::new(&web("https://example.com/2025.csv"));
    let project = demo.load(&Replaced::new());
    demo.allow(&project, true).expect("saved");
    assert_eq!(wants(demo.asks()), [""; 0]);
    demo.fill(&web("https://example.com/2026.csv"));
    assert_eq!(wants(demo.asks()), [""; 0]);
    for other in [
        "https://example.com.example.org/a.csv",
        "http://example.com/a.csv",
    ] {
        demo.fill(&web(other));
        assert_eq!(wants(demo.asks()).len(), 1, "{other}");
    }
}

/// They often have passwords, so the user hears about them.
#[test]
fn hidden_files_that_a_step_uses_are_news() {
    let demo = Demo::new(PLAIN);
    let base = demo.folder.path().canonicalize().expect("real");
    let project = base.join("project");
    for file in [
        ".env",
        "lib/tool.sh",
        "lib/deep/.token",
        "lib/.keys/a",
        "lib/.keys/.b",
        ".config/a/b.toml",
    ] {
        demo.write(&format!("project/{file}"), "x");
    }
    let uses = |files: &str| {
        demo.fill(&format!("{PLAIN}uses = [{files}]\n"));
        demo.load(&Replaced::new())
    };
    let hidden = |written: &str, real: &str| {
        asked(Permission::Hidden {
            written: written.to_owned(),
            real: project.join(real),
        })
    };
    for (files, expected) in [
        ("\"lib/tool.sh\", \"./lib/tool.sh\"", vec![]),
        ("\"x.sql\", \".env\"", vec![hidden(".env", ".env")]),
        ("\".config/a/\"", vec![hidden(".config/a/", ".config/a")]),
        (
            "\"lib/\"",
            vec![
                hidden("lib/.keys/", "lib/.keys"),
                hidden("lib/deep/.token", "lib/deep/.token"),
            ],
        ),
    ] {
        assert_eq!(news(&demo, &uses(files)), expected, "{files}");
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::symlink;
        symlink(".env", project.join("settings")).expect("link");
        symlink("../.env", project.join("data/settings")).expect("link");
        for file in ["settings", "data/settings"] {
            let found = news(&demo, &uses(&format!("\"{file}\"")));
            assert_eq!(found, [hidden(file, ".env")]);
        }
        let found = news(&demo, &uses("\"data/\""));
        assert_eq!(found, [hidden("data/settings", ".env")]);
    }

    // Many projects have these, and nobody keeps a password in them.
    for file in ["plain/.gitkeep", "plain/.gitignore", "plain/a/.DS_Store"] {
        demo.write(&format!("project/{file}"), "");
        assert_eq!(news(&demo, &uses(&format!("\"{file}\""))), [], "{file}");
    }
    assert_eq!(news(&demo, &uses("\"plain/\"")), []);
    // Only the name is harmless, and not what is around it or behind it.
    demo.write("project/.keys/.gitkeep", "");
    demo.write("project/odd/.gitkeep/key", "x");
    for (file, real) in [
        ("\".keys/.gitkeep\"", ".keys/.gitkeep"),
        ("\"odd/.gitkeep\"", "odd/.gitkeep"),
    ] {
        let found = news(&demo, &uses(file));
        assert_eq!(found, [hidden(real, real)], "{file}");
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::symlink;
        let link = |to: &str, from: &str| symlink(to, project.join(from)).expect("link");
        link(".gitkeep", "plain/notes");
        assert_eq!(news(&demo, &uses("\"plain/\"")), []);
        std::fs::create_dir(project.join("links")).expect("create");
        link("../.env", "links/.gitkeep");
        for file in ["links/", "links/.gitkeep"] {
            let found = news(&demo, &uses(&format!("\"{file}\"")));
            assert_eq!(found, [hidden("links/.gitkeep", ".env")], "{file}");
        }
    }

    // An argument that is a file is open to the step without `uses`.
    let runs = |run: &str, more: &str| {
        demo.fill(&format!(
            "[nodes.x]\nrun = [\"cat\", {run}]\ngives = \"txt\"\n{more}\n"
        ));
        demo.load(&Replaced::new())
    };
    for (run, more) in [
        ("\".env\"", ""),
        ("\"--from=.env\"", ""),
        ("\"{file}\"", "settings = { file = \".env\" }"),
        ("\".env\"", "uses = [\".env\"]"),
    ] {
        let found = news(&demo, &runs(run, more));
        assert_eq!(found, [hidden(".env", ".env")], "{run} {more}");
    }
    assert_eq!(news(&demo, &runs("\"x.sql\", \".nowhere\"", "")), []);
    #[cfg(unix)]
    {
        let found = news(&demo, &runs("\"settings\"", ""));
        assert_eq!(found, [hidden("settings", ".env")]);
    }

    // Seen once, it is known, but only for this step and this file.
    let loaded = uses("\".env\"");
    demo.allow(&loaded, true).expect("saved");
    assert_eq!(news(&demo, &loaded), []);
    assert_eq!(news(&demo, &uses("\".env\", \"lib/deep/\"")).len(), 2);
}

/// Data in the project needs no question, so nobody would hear that it is hidden.
#[test]
fn hidden_files_that_are_data_are_news() {
    let demo = Demo::new(&(data("a.csv") + PROGRAM));
    demo.write("project/.env", "x");
    demo.write("project/.keys/k.csv", "a\n1\n");
    demo.write("project/more/deep/.token", "x");
    let project = demo.folder.path().join("project");
    let project = project.canonicalize().expect("real");
    let found = |location: &str| {
        demo.fill(&(data(location) + PROGRAM));
        let loaded = demo.load(&Replaced::new());
        news(&demo, &loaded)
    };
    let hidden = |written: &str, real: &str| Asked {
        step: "a".to_owned(),
        permission: Permission::Hidden {
            written: written.to_owned(),
            real: project.join(real),
        },
    };
    let complete = demo.folder.path().join("project/.env");
    let complete = complete.display().to_string().replace('\\', "/");
    for (location, expected) in [
        ("a.csv", vec![]),
        ("data/", vec![]),
        (".env", vec![hidden(".env", ".env")]),
        (&complete, vec![hidden(&complete, ".env")]),
        (".keys/k.csv", vec![hidden(".keys/k.csv", ".keys/k.csv")]),
        (
            "more/",
            vec![hidden("more/deep/.token", "more/deep/.token")],
        ),
    ] {
        assert_eq!(found(location), expected, "{location}");
    }
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(".env", project.join("notes.csv")).expect("link");
        assert_eq!(found("notes.csv"), [hidden("notes.csv", ".env")]);
    }

    let loaded = demo.load(&Replaced::new());
    demo.allow(&loaded, true).expect("saved");
    assert_eq!(news(&demo, &loaded), []);

    // A dot in front of the project itself says nothing.
    let inside = demo.folder.path().join(".work/project");
    let plain = inside
        .join("a.csv")
        .display()
        .to_string()
        .replace('\\', "/");
    let start = "[project]\nname = \"demo\"\nformat = 1\n";
    demo.write(".work/project/a.csv", "a\n1\n");
    demo.write(
        ".work/project/cakrawala.toml",
        &format!("{start}{}{PROGRAM}", data(&plain)),
    );
    let loaded = project::load(&inside).expect("valid");
    assert_eq!(news(&demo, &loaded), []);
}

/// Another project in the same place has another code.
#[test]
fn permissions_belong_to_one_project() {
    let demo = Demo::new(PLAIN);
    let project = allowing(&demo, "\"network\"");
    demo.allow(&project, true).expect("saved");
    demo.write("project/.cakrawala/id", "another");
    assert_eq!(news(&demo, &project), [asked(Permission::Network)]);
}

/// Without a sandbox, a program can do everything the user can. So the user hears of each,
/// but not of another content of the same script (D10).
#[test]
fn without_a_sandbox_each_new_program_is_news() {
    let demo = Demo::new(PLAIN);
    let packages = "[project]\nname = \"demo\"\nversion = \"0\"\n";
    demo.write("project/pyproject.toml", packages);
    demo.write("project/uv.lock", "version = 1\n");
    demo.write("project/x.py", "def run(): return 1");
    demo.write("project/y.py", "def run(): return 2");
    let approvals = demo.approvals();
    let asks = |nodes: &str, has_sandbox| {
        demo.fill(nodes);
        let project = demo.load(&Replaced::new());
        let checked = approvals.check(&project, has_sandbox).expect("readable");
        let wants = checked.err().map(|question| question.wants);
        let wants = wants.into_iter().flatten().map(|want| want.node);
        wants.collect::<Vec<_>>()
    };
    let python = "[nodes.p]\ncode = \"x.py\"\ngives = \"txt\"\n";
    let known = format!("{PLAIN}{python}");
    assert_eq!(asks(&known, false), ["p", "x"]);
    demo.allow(&demo.load(&Replaced::new()), false)
        .expect("saved");
    for (from, to, expected) in [
        ("", "", vec![]),
        ("[\"echo\"]", "[\"echo\", \"hi\"]", vec!["x"]),
        ("[\"echo\"]", "[\"printf\"]", vec!["x"]),
        ("x.py", "y.py", vec!["p"]),
        ("[nodes.x]", "[nodes.other]", vec!["other"]),
        ("\"txt\"", "\"csv\"", vec![]),
    ] {
        let nodes = known.replace(from, to);
        assert_eq!(asks(&nodes, false), expected, "{to}");
        // Its walls hold it there.
        assert_eq!(asks(&nodes, true), [""; 0], "{to}");
    }
    demo.write("project/x.py", "def run(): return 3");
    assert_eq!(asks(&known, false), [""; 0]);
}

#[test]
fn two_answers_at_the_same_time_both_count() {
    let demo = Demo::new(PLAIN);
    let approvals = demo.approvals();
    let project = demo.load(&Replaced::new());
    // The code of the project is there before.
    demo.allow(&project, true).expect("saved");
    let node = |name: usize| {
        format!("[nodes.x{name}]\nrun = [\"echo\"]\nallow = [\"network\"]\ngives = \"txt\"\n")
    };
    let questions: Vec<_> = (0..40)
        .map(|name| {
            demo.fill(&node(name));
            let project = demo.load(&Replaced::new());
            let question = approvals.question(&project, true).expect("readable");
            question.expect("a question")
        })
        .collect();
    std::thread::scope(|scope| {
        for question in &questions {
            scope.spawn(|| approvals.allow(question).expect("saved"));
        }
    });
    let all: String = (0..40).map(node).collect();
    demo.fill(&all);
    let project = demo.load(&Replaced::new());
    assert!(approvals.is_approved(&project, true).expect("readable"));
}

/// The question showed them, and what is in one can be the whole program.
#[test]
fn without_a_sandbox_another_setting_in_an_argument_is_news() {
    let step = |word: &str, more: &str| {
        format!(
            "[nodes.x]\nrun = [\"bash\", \"-c\", \"{{word}}\"]\nsettings = {{ word = \"{word}\" }}\ngives = \"txt\"\n{more}"
        )
    };
    let demo = Demo::new(&step("echo hello", ""));
    let approvals = demo.approvals();
    demo.allow(&demo.load(&Replaced::new()), false)
        .expect("saved");
    for (word, more, expected) in [
        ("echo hello", "", false),
        ("cat private.csv", "", true),
        ("echo hello", "limits = { time = \"1 min\" }\n", false),
    ] {
        demo.fill(&step(word, more));
        let project = demo.load(&Replaced::new());
        let asks = |has_sandbox| {
            let checked = approvals.check(&project, has_sandbox).expect("readable");
            checked.is_err()
        };
        assert_eq!(asks(false), expected, "{word}");
        assert!(!asks(true), "{word}");
    }
}

/// A yes to files from the web says nothing about what is on this computer.
#[test]
fn a_file_of_the_user_next_to_the_web_is_news() {
    let node = |name: &str| format!("[nodes.{name}]\ndata = \"https://example.com/{name}\"\n");
    let web = node("b.csv").replace("nodes.b.csv", "nodes.b")
        + &node("c.csv").replace("nodes.c.csv", "nodes.c");
    let demo = Demo::new(&web);
    let question = demo.asks().expect("asks");
    assert!(question.wants[0].what.contains("together with other data"));
    demo.approvals().allow(&question).expect("saved");
    assert!(demo.asks().is_none());
    demo.fill(&(web + &data("a.csv")));
    assert_eq!(wants(demo.asks()).len(), 2);
}
