//! Makes one query out of a step and the steps it reads, because they run in
//! the database as one.

use std::collections::BTreeSet;
use std::ops::Range;

use crate::manifest::{Kind, Node};
use crate::project::Project;

/// The text that goes to the database, and whose SQL is where in it.
#[derive(Debug, Default)]
pub(crate) struct Query {
    pub text: String,
    parts: Vec<Part>,
    /// Whether a step in it uses `LIMIT`.
    pub has_limit: bool,
    /// Whether a step in it uses `ORDER BY`, also only for a part of its work.
    pub has_order: bool,
}

/// Leaves only one source for each input of a node.
pub(crate) type Pick<'a> = &'a dyn Fn(&Node) -> Node;

#[derive(Debug)]
struct Part {
    step: String,
    range: Range<usize>,
    /// Where this begins in the file of the step.
    start: usize,
}

impl Query {
    pub fn new(project: &Project, node: &Node, pick: Pick<'_>) -> Result<Self, String> {
        let mut query = Self::default();
        query.add(project, node, pick)?;
        Ok(query)
    }

    fn add(&mut self, project: &Project, node: &Node, pick: Pick<'_>) -> Result<(), String> {
        let node = &pick(node);
        let gone = || format!("`{}` was added after the run started", node.name);
        let code = project.remote_code.get(&node.name).ok_or_else(gone)?;
        // Each step sees only its own inputs, under its own names for them. With
        // several, they would also see each other, and `orders` in one could be
        // another one and not the table. So they first get names that no SQL has.
        let has_several = node.inputs.len() > 1;
        for (index, input) in node.inputs.iter().enumerate() {
            self.text += if index == 0 { "WITH " } else { ", " };
            self.text += &match has_several {
                true => format!("\"{}\" AS (\n", own_name(index)),
                false => format!("\"{}\" AS (\n", input.name),
            };
            let mut nodes = project.nodes.iter();
            let source = nodes
                .find(|node| node.name == input.node)
                .ok_or_else(gone)?;
            self.add(project, source, pick)?;
            self.text += "\n)";
        }
        if has_several {
            // ClickHouse knows a name also before the place where it is made, so
            // this has to be further inside.
            self.text += "\nSELECT * FROM (\n";
            for (index, input) in node.inputs.iter().enumerate() {
                self.text += if index == 0 { "WITH " } else { ", " };
                let own = own_name(index);
                self.text += &format!("\"{}\" AS (SELECT * FROM \"{own}\")", input.name);
            }
        }
        let sql = &code.read.sql;
        self.has_limit |= has_word(sql, "limit");
        self.has_order |= has_word(sql, "order");
        if !node.inputs.is_empty() {
            self.text += "\nSELECT * FROM (\n";
        }
        let begin = self.text.len();
        self.text += sql;
        self.parts.push(Part {
            step: node.name.clone(),
            range: begin..self.text.len(),
            start: code.text.find(&sql[..]).unwrap_or(0),
        });
        if !node.inputs.is_empty() {
            self.text += "\n) AS result";
        }
        if has_several {
            self.text += "\n) AS result";
        }
        Ok(())
    }

    /// Where this name is, if it is in only one place.
    pub fn only(&self, name: &str) -> Option<usize> {
        let mut places = words(&self.text, name);
        let at = places.next().filter(|_| !name.is_empty())?;
        places.next().is_none().then_some(at)
    }

    /// Whose SQL is at this byte of the text, and where in its file.
    pub fn place(&self, offset: usize) -> Option<(&str, usize)> {
        let part = self
            .parts
            .iter()
            .find(|part| part.range.contains(&offset))?;
        Some((&part.step, offset - part.range.start + part.start))
    }
}

/// Where this stands as a whole word.
fn words<'a>(text: &'a str, word: &'a str) -> impl Iterator<Item = usize> + 'a {
    let is_part = |letter: Option<char>| {
        letter.is_some_and(|letter| letter.is_alphanumeric() || letter == '_')
    };
    let places = text.match_indices(word).filter(move |(at, word)| {
        let (before, after) = (&text[..*at], &text[at + word.len()..]);
        !is_part(before.chars().next_back()) && !is_part(after.chars().next())
    });
    places.map(|(at, _)| at)
}

fn has_word(sql: &str, word: &str) -> bool {
    words(&sql.to_ascii_lowercase(), word).next().is_some()
}

/// Whether the order of the rows counts for this step: it uses `ORDER BY`, or can pass on
/// the order of a step that does. What makes groups or takes rows together cannot.
pub(crate) fn has_order(project: &Project, node: &Node) -> bool {
    const TOGETHER: &[&str] = &["group", "distinct", "union", "intersect", "except"];
    let mut open = vec![&node.name];
    let mut seen = BTreeSet::new();
    while let Some(name) = open.pop() {
        // There can be many ways to the same one.
        let Some(code) = project.remote_code.get(name).filter(|_| seen.insert(name)) else {
            continue;
        };
        let has = |word: &&str| has_word(&code.text, word);
        if has(&"order") {
            return true;
        }
        let node = project.nodes.iter().find(|node| node.name == *name);
        let inputs = node.filter(|_| !TOGETHER.iter().any(has));
        open.extend(
            inputs
                .into_iter()
                .flat_map(|node| &node.inputs)
                .map(|input| &input.node),
        );
    }
    false
}

/// Every step whose SQL is a part of this one, with itself.
pub(crate) fn parts<'a>(project: &'a Project, node: &'a Node) -> Vec<&'a Node> {
    let mut found = vec![node];
    let mut next = 0;
    while let Some(node) = found.get(next).copied() {
        next += 1;
        for input in &node.inputs {
            let source = project.nodes.iter().find(|node| node.name == input.node);
            let source = source.filter(|node| matches!(node.kind, Kind::Remote(_)));
            if !found.iter().any(|node| node.name == input.node) {
                found.extend(source);
            }
        }
    }
    found
}

/// No step can be called like this, because of the space.
fn own_name(index: usize) -> String {
    format!("cakrawala {}", index + 1)
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;
    use crate::database::{Brand, Text};
    use crate::project::{self, Replaced};
    use crate::run::Failure;

    /// Good enough for SQL without quotes.
    fn read(_: Brand, sql: &str) -> Result<Text, Failure> {
        let mut text = Text {
            sql: sql.trim().trim_end_matches(';').to_owned(),
            ..Text::default()
        };
        for word in sql.split_whitespace() {
            *text.names.entry(word.to_owned()).or_default() += 1;
        }
        Ok(text)
    }

    #[test]
    fn a_step_can_pass_on_the_order_of_another_one() {
        let folder = tempfile::tempdir().expect("folder");
        let write = |name: &str, text: &str| {
            fs::write(folder.path().join(name), text).expect("write");
        };
        let mut manifest = "[project]\nname = \"demo\"\nformat = 1\n\
             [connections.shop]\ntype = \"clickhouse\"\n"
            .to_owned();
        for (name, inputs, sql) in [
            ("sorted", "[]", "SELECT n FROM t ORDER BY n"),
            ("few", "[\"sorted\"]", "SELECT n FROM sorted"),
            ("more", "[\"few\"]", "SELECT n FROM few"),
            ("groups", "[\"few\"]", "SELECT n FROM few GROUP BY n"),
            ("plain", "[]", "SELECT n FROM t"),
        ] {
            manifest += &format!(
                "[nodes.{name}]\ncode = \"{name}.sql\"\nconnection = \"shop\"\ninputs = {inputs}\n"
            );
            write(&format!("{name}.sql"), sql);
        }
        write("cakrawala.toml", &manifest);
        let project = project::load_reading(folder.path(), &Replaced::new(), read).expect("valid");
        let with = project
            .nodes
            .iter()
            .filter(|node| has_order(&project, node));
        let mut with: Vec<&str> = with.map(|node| &node.name[..]).collect();
        with.sort_unstable();
        assert_eq!(with, ["few", "more", "sorted"]);
    }

    #[test]
    fn steps_become_one_query_and_mistakes_find_their_way_back() {
        let folder = tempfile::tempdir().expect("folder");
        let step = |name: &str, inputs: &str| {
            format!(
                "[nodes.{name}]\ncode = \"{name}.sql\"\nconnection = \"shop\"\ninputs = {inputs}\n"
            )
        };
        let manifest = [
            "[project]\nname = \"demo\"\nformat = 1\n[connections.shop]\ntype = \"clickhouse\"\n",
            &step("a", "[]"),
            &step("b", "{ rows = \"a\" }"),
            &step("c", "[\"a\", \"b\"]"),
        ]
        .concat();
        let files = [
            ("cakrawala.toml", &manifest[..]),
            ("a.sql", "\n\nSELECT 1 AS n FROM t;\n"),
            ("b.sql", "SELECT n FROM rows"),
            ("c.sql", "SELECT x FROM a , b -- the end"),
        ];
        for (name, text) in files {
            fs::write(folder.path().join(name), text).expect("write");
        }
        let project = project::load_reading(folder.path(), &Replaced::new(), read).expect("valid");
        let node = |name: &str| {
            let mut nodes = project.nodes.iter();
            nodes.find(|node| node.name == name).expect("a node")
        };
        let query = Query::new(&project, node("c"), &Node::clone).expect("a query");
        assert_eq!(
            query.text,
            "WITH \"cakrawala 1\" AS (\nSELECT 1 AS n FROM t\n), \"cakrawala 2\" AS (\n\
             WITH \"rows\" AS (\nSELECT 1 AS n FROM t\n)\n\
             SELECT * FROM (\nSELECT n FROM rows\n) AS result\n)\n\
             SELECT * FROM (\n\
             WITH \"a\" AS (SELECT * FROM \"cakrawala 1\"), \
             \"b\" AS (SELECT * FROM \"cakrawala 2\")\n\
             SELECT * FROM (\nSELECT x FROM a , b -- the end\n) AS result\n) AS result"
        );
        let at = |text: &str| query.place(query.text.find(text).expect("there"));
        // The first line of `a` with something on it is the third.
        assert_eq!(at("1 AS n"), Some(("a", 9)));
        assert_eq!(at("n FROM rows"), Some(("b", 7)));
        assert_eq!(at("x FROM a"), Some(("c", 7)));
        assert_eq!(at("WITH"), None);
        let names = parts(&project, node("c")).into_iter();
        let names: Vec<&str> = names.map(|node| &node.name[..]).collect();
        assert_eq!(names, ["c", "a", "b"]);
        // It runs alone if nobody reads it.
        let query = Query::new(&project, node("a"), &Node::clone).expect("a query");
        assert_eq!(query.text, "SELECT 1 AS n FROM t");
    }
}
