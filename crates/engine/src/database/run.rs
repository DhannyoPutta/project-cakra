//! Runs a step in its database and brings the result home.

use std::fs;
use std::sync::atomic::AtomicBool;

use super::query::Query;
use super::{Amount, Answer, Database, Form, Login};
use crate::command::{OUTPUT, Type};
use crate::limits::Limits;
use crate::manifest::{Kind, Node, Remote};
use crate::problem::{Problem, line_at};
use crate::project::{Project, command};
use crate::run::{Broken, Failure, Format, Job, JobInput, Run, Source, Why};
use crate::store::{Draft, Saved};

impl Run<'_> {
    pub(crate) fn remote(&self, remote: &Remote, mut draft: Draft) -> Result<Saved, Broken> {
        let problem = |message: String| self.problem(message);
        let login = self.project.login(&remote.connection).map_err(problem)?;
        // Of several sources, only the one that ran has a recipe.
        let pick = |node: &Node| {
            let mut node = node.clone();
            if node.has_several_sources() {
                node.inputs
                    .retain(|input| self.recipes.contains_key(&input.node));
            }
            node
        };
        let query = Query::new(self.project, self.node, &pick).map_err(problem)?;
        let explain = |failure| self.explain_remote(remote, &query, failure);
        let database = super::open(login).map_err(explain)?;
        self.refuse_too_much(&*database, login, remote, &query)?;
        self.budget.start();
        let answer = self
            .budget
            .watch(draft.folder(), |stop| {
                database.run(&query.text, draft.folder(), stop)
            })
            .map_err(explain)?;
        let job = keep(answer, remote.choice, &draft, self.sharing);
        self.engine_job(job)
            // The query of this job is ours, so a place in it says nothing.
            .map_err(|failure| self.broken(failure))?;
        if !remote.choice {
            self.compare_by_rows(&query, &mut draft)
                .map_err(|failure| self.broken(failure))?;
        }
        self.save(draft)
            .map_err(|message| self.problem(message).into())
    }

    /// The database is asked again and again, and often says the same. The steps
    /// after this one then do not have to run. Without `ORDER BY`, the same rows
    /// come in another order each time, so that only counts with it.
    fn compare_by_rows(&self, query: &Query, draft: &mut Draft) -> Result<(), Failure> {
        let rows = draft.file("rows.csv");
        let from = match query.has_order {
            true => "(SELECT row_number() OVER () AS \"the place\", * FROM answer)",
            false => "answer",
        };
        let job = Job {
            step: None,
            helps: None,
            sql: format!(
                "SELECT count(*) AS rows, sum(hash(*COLUMNS(*))) AS sum,
                     typeof(any_value(\"the row\")) AS columns
                 FROM {from} AS \"the row\""
            ),
            inputs: vec![JobInput {
                name: "answer".to_owned(),
                source: Source::Saved(draft.result(OUTPUT, &Type::Table)),
            }],
            steps: Vec::new(),
            output: rows.clone(),
            format: Format::Csv,
            spill: draft.file("spill"),
            sharing: self.sharing,
            limits: Limits::default(),
        };
        self.engine_job(job)?;
        let unread = |error| format!("could not look at the result: {error}");
        let rows = fs::read_to_string(rows).map_err(unread)?;
        let made_of = (&self.project.duckdb_version, &query.text, rows);
        Ok(draft.identify(OUTPUT, &made_of).map_err(unread)?)
    }

    /// The database stops at the limit too, but only after reading that much.
    fn refuse_too_much(
        &self,
        database: &dyn Database,
        login: &Login,
        remote: &Remote,
        query: &Query,
    ) -> Result<(), Problem> {
        if !login.brand.can_limit_reading() || query.has_limit {
            return Ok(());
        }
        let estimate = Estimate {
            // A mistake in the SQL appears again when it runs, with more about it.
            amount: database.estimate(&query.text, self.stop).unwrap_or(None),
            has_limit: query.has_limit,
        };
        match estimate.over(login) {
            Some(bytes) => Err(self.problem(too_much(bytes, login, remote, &self.connect(remote)))),
            None => Ok(()),
        }
    }

    fn connect(&self, remote: &Remote) -> String {
        let words = format!("connect {}", remote.connection);
        command(&words, &self.project.folder)
    }

    fn explain_remote(&self, remote: &Remote, query: &Query, mut failure: Failure) -> Broken {
        if failure.why != Why::Mistake {
            return self.broken(failure);
        }
        if failure.is_login {
            let command = self.connect(remote);
            failure.message += &format!(".\n  Change the login or its limits:  {command}");
            return self.problem(failure.message).into();
        }
        let place = place(query, &failure);
        let step = place.map_or(&self.node.name[..], |(step, _)| step);
        let (Some(path), Some(code)) =
            (path(self.project, step), self.project.remote_code.get(step))
        else {
            return self.problem(failure.message).into();
        };
        let line = place.map(|(_, offset)| line_at(&code.text, offset));
        Problem::new(path, line, failure.message).into()
    }
}

fn too_much(bytes: f64, login: &Login, remote: &Remote, command: &str) -> String {
    format!(
        "it would read about {} in {}, and your limit is {} for each step.\n  \
         Read less, for example with a shorter time in WHERE,\n  \
         or change the limit:  {command}",
        super::size(bytes),
        remote.connection,
        super::size(login.limits.read as f64),
    )
}

/// Where the mistake is. Some errors only name something that does not exist, and
/// then it is there where that name is.
fn place<'a>(query: &'a Query, failure: &Failure) -> Option<(&'a str, usize)> {
    let named = || {
        let (_, rest) = failure.message.split_once("Unknown ")?;
        let (_, rest) = rest.split_once(" identifier ")?;
        let quote = rest.chars().next().filter(|quote| "`'".contains(*quote))?;
        query.only(rest[1..].split(quote).next()?)
    };
    query.place(failure.offset.or_else(named)?)
}

fn path<'a>(project: &'a Project, step: &str) -> Option<&'a str> {
    let node = project.nodes.iter().find(|node| node.name == step)?;
    match &node.kind {
        Kind::Remote(remote) => Some(&remote.path),
        _ => None,
    }
}

/// Turns the answer into a result like any other.
fn keep(answer: Answer, is_choice: bool, draft: &Draft, sharing: usize) -> Job {
    let file = answer.file.to_string_lossy().into_owned();
    let source = match answer.form {
        Form::Parquet => Source::Parquet(file),
        Form::Csv { columns, longest } => Source::Typed {
            file,
            columns,
            longest,
        },
    };
    // Some databases say 1 and 0 for yes and no.
    let sql = match is_choice {
        true => {
            "SELECT CASE CAST(COLUMNS(*) AS VARCHAR)
                 WHEN 'true' THEN true WHEN '1' THEN true
                 WHEN 'false' THEN false WHEN '0' THEN false
                 ELSE error('a choice has to give true or false, or 1 or 0') END
             FROM answer"
        }
        false => "FROM answer",
    };
    let (kind, format) = match is_choice {
        true => (Type::Choice, Format::Choice),
        false => (Type::Table, Format::DuckDb),
    };
    Job {
        step: None,
        helps: None,
        sql: sql.to_owned(),
        inputs: vec![JobInput {
            name: "answer".to_owned(),
            source,
        }],
        steps: Vec::new(),
        output: draft.result(OUTPUT, &kind),
        format,
        spill: draft.file("spill"),
        sharing,
        limits: Limits::default(),
    }
}

/// What a database says about a query before it runs.
pub(crate) struct Estimate {
    pub amount: Option<Amount>,
    /// Whether it has `LIMIT`. Then it often reads far less than the amount.
    has_limit: bool,
}

impl Estimate {
    /// How much it would read, if that is more than the user allows.
    pub fn over(&self, login: &Login) -> Option<f64> {
        let bytes = self.amount?.bytes?;
        let counts = login.brand.can_limit_reading() && !self.has_limit;
        (counts && bytes > login.limits.read as f64).then_some(bytes)
    }
}

/// What a step would read together with those that are a part of it, as far as
/// the database says. A step can read the same through several sources, and
/// the first one stands for all.
pub(crate) fn estimate(
    project: &Project,
    node: &Node,
    database: &dyn Database,
    stop: &AtomicBool,
) -> Result<Estimate, Failure> {
    let pick = |node: &Node| node.with_sources(0);
    let query = Query::new(project, node, &pick).map_err(Failure::new)?;
    let amount = database
        .estimate(&query.text, stop)
        .map_err(|mut failure| {
            let place = place(&query, &failure);
            let place = place.map(|(step, offset)| (step.to_owned(), offset));
            failure.step = place.as_ref().map(|(step, _)| step.clone());
            failure.offset = place.map(|(_, offset)| offset);
            failure
        })?;
    Ok(Estimate {
        amount,
        has_limit: query.has_limit,
    })
}
