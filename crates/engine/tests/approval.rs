//! When a project has to ask before it runs.

use std::path::Path;

use cakrawala_engine::approval::{Approvals, Question};
use cakrawala_engine::database::logins::Logins;
use cakrawala_engine::database::{Brand, Login, Password};
use cakrawala_engine::project::{self, Project, Replaced};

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

    fn asks(&self) -> Option<Question> {
        self.asks_with(&Replaced::new())
    }

    fn asks_with(&self, replaced: &Replaced) -> Option<Question> {
        let checked = self.approvals().check(&self.load(replaced));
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
    assert!(question.runs_programs);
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
    let give =
        |demo: &Demo| Replaced::from([("a".to_owned(), demo.folder.path().join("outside.csv"))]);
    let demo = Demo::new(&(data("a.csv") + SQL));
    assert_eq!(wants(demo.asks_with(&give(&demo))), Vec::<String>::new());

    let web = "[nodes.b]\ndata = \"https://example.com/b.csv\"\n";
    let demo = Demo::new(&(data("a.csv") + web + SQL));
    assert_eq!(wants(demo.asks_with(&give(&demo))).len(), 1);

    // `cakrawala approve` has to offer this too, or a pipe could never run.
    let demo = Demo::new(&(data("https://example.com/a.csv") + SQL));
    assert_eq!(wants(demo.asks()), Vec::<String>::new());
    let project = demo.load(&Replaced::new());
    assert!(demo.approvals().question(&project).is_some());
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
    demo.approvals().allow(&project).expect("saved");
    assert!(demo.asks().is_none());
    demo.fill(&(data("../outside.csv") + PROGRAM));
    assert!(demo.asks().is_none());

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
        let replaced = Replaced::from([(node.to_owned(), Path::new(file).to_owned())]);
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

/// Its steps fail later and say why. The others go on.
#[cfg(unix)]
#[test]
fn a_folder_that_cannot_be_listed_does_not_stop_the_question() {
    let demo = Demo::new(&(data("data/") + PROGRAM));
    let link = demo.folder.path().join("project/data/link");
    std::os::unix::fs::symlink(demo.folder.path(), link).expect("link");
    assert_eq!(wants(demo.asks()), ["run a program"]);
    let project = demo.load(&Replaced::new());
    demo.approvals().allow(&project).expect("saved");
    assert!(demo.asks().is_none());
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
        let question = demo.approvals().check(&project).expect("readable").err();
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
    demo.approvals().allow(&project).expect("saved");
    assert_eq!(asks().0, Vec::<String>::new());
    assert!(demo.approvals().is_approved(&project).expect("readable"));

    // The same user of the same server sees the same data.
    sign_in("db.example.com:8443", "sari", "two");
    assert_eq!(asks().0, Vec::<String>::new());

    sign_in("db.example.com:8443", "budi", "two");
    let (found, project) = asks();
    assert_eq!(found, ["ask ClickHouse at db.example.com:8443, as budi"]);
    assert!(!demo.approvals().is_approved(&project).expect("readable"));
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
