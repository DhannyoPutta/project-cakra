//! The questions of a model, one below the other. It only draws a tree that a step made, and trains
//! nothing.

use std::collections::HashMap;

use super::figure::{Axis, Body, Chart, Figure, Mark, Said, Series, Val};
use super::reading::{Reading, counted, plain};
use super::rows::{Wanted, parts};
use super::{FROM, Group, NO_CLASH, Part, Setting, Takes};
use crate::approval::visible;
use crate::run::Failure;

/// A question, or a result where no question follows.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Node {
    pub text: String,
    /// Which one of these nodes is above it.
    pub parent: Option<usize>,
    pub level: usize,
    /// The answer that leads to it, if there are two.
    pub way: String,
    pub is_result: bool,
    /// Which series it says.
    pub series: Option<usize>,
    /// What it really says, where its series is made of several.
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub says: Option<String>,
    pub amount: Option<f64>,
    /// How sure it is, from 0 to 1.
    pub score: Option<f64>,
    /// So many nodes under it are not shown.
    pub below: usize,
    pub said: Vec<Said>,
}

pub(super) const PART: Part = Part {
    name: "decision_tree",
    title: "Decision tree",
    group: Group::Model,
    about: "The questions that a model asks, one after the other, and what it says in the end. The \
            table has one row for each node. Of two below the same question, the first row is for \
            yes and the second one for no. It shows two questions deep, and says how many nodes \
            are further down.",
    settings: &[
        FROM,
        Setting::needed(
            "node",
            Takes::Column,
            "the column that says which node it is, such as its number",
        ),
        Setting::needed(
            "parent",
            Takes::Column,
            "the column with the node above it. It is empty for the first one",
        ),
        Setting::needed("text", Takes::Column, "the column with the question"),
        Setting::free(
            "by",
            Takes::Column,
            "the column with what the model says at this node, one colour each",
        ),
        Setting::free(
            "of",
            Takes::Numbers,
            "the column with how many rows come to this node. More make a wider line",
        ),
        Setting::free(
            "score",
            Takes::Numbers,
            "the column with which part of these rows is as `by` says, from 0 to 1",
        ),
    ],
    example: r#"show = { part = "decision_tree", from = "tree", node = "node", parent = "parent", text = "question", by = "says", of = "guests", score = "sure" }"#,
    looks: &[&["colours", "names", "format", "legend"]],
    clash: NO_CLASH,
    count,
};

/// Below the first one. Under these, no words have room.
const LEVELS: usize = 2;
/// Beside each other.
const MOST_BESIDE: usize = 6;
const MOST_NODES: usize = 10_000;

struct Row {
    name: String,
    parent: Option<String>,
    text: String,
    series: Option<usize>,
    says: Option<String>,
    amount: Option<f64>,
    score: Option<f64>,
}

/// Which nodes are where, each by its number.
struct Tree {
    parents: Vec<Option<usize>>,
    children: Vec<Vec<usize>>,
    levels: Vec<usize>,
    /// From the first one down, level after level.
    order: Vec<usize>,
    /// How many are under each.
    under: Vec<usize>,
}

fn count(reading: &Reading<'_>) -> Result<Figure, Failure> {
    let table = visible(&reading.table().called);
    let (group, groups) = match reading.has("by") {
        true => {
            let by = Some("by");
            parts(reading, Wanted { by, ..Wanted::NONE })?.group
        }
        false => ("NULL".to_owned(), Vec::new()),
    };
    let numbers = |setting: &str| match reading.has(setting) {
        true => reading.numbers(setting),
        false => Ok("NULL::DOUBLE".to_owned()),
    };
    let says = match reading.has("by") {
        true => reading.column("by")?.words(),
        false => "NULL::VARCHAR".to_owned(),
    };
    let from = format!(
        "SELECT {} AS w, {} AS p, {} AS t, CAST({group} AS BIGINT) AS s, {says} AS b, {} AS n, {} AS c FROM {}",
        reading.column("node")?.words(),
        reading.column("parent")?.words(),
        reading.column("text")?.words(),
        numbers("of")?,
        numbers("score")?,
        reading.from()
    );
    let (all, own): (u64, u64) = reading
        .one(&format!("SELECT count(*), count(w) FROM ({from})"), |row| {
            Ok((row.get(0)?, row.get(1)?))
        })?;
    if own > MOST_NODES as u64 {
        return Err(Failure::new(format!(
            "`{table}` has {}, and there is room for 10,000. Train a tree that asks fewer \
             questions, or add a step that keeps the upper ones",
            counted(own, "node", "nodes")
        )));
    }
    let rows = reading.all(&format!("FROM ({from}) WHERE w IS NOT NULL"), |row| {
        Ok(Row {
            name: row.get(0)?,
            parent: row.get(1)?,
            text: row.get::<_, Option<String>>(2)?.unwrap_or_default(),
            series: row.get::<_, Option<i64>>(3)?.map(|at| at as usize),
            says: row.get(4)?,
            amount: row.get(5)?,
            score: row.get(6)?,
        })
    })?;
    if rows.is_empty() {
        return Ok(Figure::nothing(
            "There is no tree yet, because no row has a node.",
        ));
    }
    let wrong = |setting: &str, what: String| -> Result<Failure, Failure> {
        let column = visible(&reading.column(setting)?.name);
        Ok(Failure::new(format!("`{column}` in `{table}` {what}")))
    };
    if let Some(one) = rows
        .iter()
        .filter_map(|row| row.score)
        .find(|one| !(0.0..=1.0).contains(one))
    {
        return Err(wrong(
            "score",
            format!("has {}, and a part of the rows is from 0 to 1", plain(one)),
        )?);
    }
    if let Some(one) = rows
        .iter()
        .filter_map(|row| row.amount)
        .find(|one| *one < 0.0)
    {
        return Err(wrong(
            "of",
            format!("has {}, and no node can have less than 0", plain(one)),
        )?);
    }
    let tree = match Tree::new(&rows) {
        Ok(tree) => tree,
        Err((setting, what)) => return Err(wrong(setting, what)?),
    };
    let mut left_out = Vec::new();
    if own < all {
        let gone = counted(all - own, "row", "rows");
        left_out.push(format!("{gone} without a node left out"));
    }
    let shown = tree.shown();
    if shown.len() < rows.len() {
        let gone = counted((rows.len() - shown.len()) as u64, "node", "nodes");
        left_out.push(format!("{gone} further down not shown"));
    }
    let names = Names {
        groups: groups.clone(),
        of: match reading.has("of") {
            true => reading.column("of")?.name.clone(),
            false => String::new(),
        },
        by: match reading.has("by") {
            true => reading.column("by")?.name.clone(),
            false => String::new(),
        },
        score: match reading.has("score") {
            true => reading.column("score")?.name.clone(),
            false => String::new(),
        },
    };
    Ok(Figure {
        about: match reading.has("of") {
            true => format!(
                "one question after the other; a wider line has more {}",
                names.of
            ),
            false => "one question after the other".to_owned(),
        },
        left_out,
        now: names.now(&rows, &tree),
        body: Body::Chart(Chart {
            marks: vec![Mark::Tree {
                nodes: names.nodes(&rows, &tree, &shown),
                of: names.of.clone(),
            }],
            ..Chart::new(
                Axis::words(Vec::new()),
                Axis::words(Vec::new()),
                Series::all(&groups),
            )
        }),
    })
}

impl Tree {
    /// Or which setting is wrong, and why. A stranger can give any table, so nothing here follows
    /// a way before it is known that it ends.
    fn new(rows: &[Row]) -> Result<Self, (&'static str, String)> {
        let mut numbers: HashMap<&str, usize> = HashMap::new();
        for (i, row) in rows.iter().enumerate() {
            if numbers.insert(&row.name, i).is_some() {
                let name = visible(&row.name);
                return Err((
                    "node",
                    format!("has `{name}` more than once, and each node needs one row"),
                ));
            }
        }
        let mut parents = Vec::new();
        let mut children = vec![Vec::new(); rows.len()];
        let mut first = None;
        for (i, row) in rows.iter().enumerate() {
            let parent = match &row.parent {
                None => None,
                Some(name) => Some(*numbers.get(&name[..]).ok_or_else(|| {
                    let (name, own) = (visible(name), visible(&row.name));
                    (
                        "parent",
                        format!("says `{name}` for the node `{own}`, and there is no such node. Leave it empty for the first one"),
                    )
                })?),
            };
            match (parent, first) {
                (Some(parent), _) => children[parent].push(i),
                (None, None) => first = Some(i),
                (None, Some(first)) => {
                    let (one, other) = (visible(&rows[first].name), visible(&row.name));
                    return Err((
                        "parent",
                        format!(
                            "is empty for `{one}` and for `{other}`, and a tree has one first node"
                        ),
                    ));
                }
            }
            parents.push(parent);
        }
        let mut levels = vec![None; rows.len()];
        let mut order: Vec<usize> = first.into_iter().collect();
        for one in &order {
            levels[*one] = Some(0);
        }
        // Each has one parent, so nothing comes twice, and what is in a circle never comes.
        let mut next = 0;
        while let Some(&one) = order.get(next) {
            next += 1;
            for &child in &children[one] {
                levels[child] = levels[one].map(|level| level + 1);
                order.push(child);
            }
        }
        if let Some(lost) = levels.iter().position(Option::is_none) {
            let name = visible(&rows[lost].name);
            return Err((
                "parent",
                format!(
                    "goes in a circle: from `{name}`, one never comes to a first node without a parent"
                ),
            ));
        }
        let mut under = vec![0; rows.len()];
        for &one in order.iter().rev() {
            if let Some(parent) = parents[one] {
                under[parent] += under[one] + 1;
            }
        }
        Ok(Self {
            parents,
            children,
            levels: levels.into_iter().flatten().collect(),
            order,
            under,
        })
    }

    /// The upper ones, as far down as all of a level have room beside each other.
    fn shown(&self) -> Vec<usize> {
        let wide = |level: usize| {
            let own = self.levels.iter().filter(|one| **one == level);
            own.count()
        };
        let deepest = (1..=LEVELS).take_while(|level| wide(*level) <= MOST_BESIDE);
        let deepest = deepest.last().unwrap_or(0);
        let mut shown = self.order.clone();
        shown.retain(|one| self.levels[*one] <= deepest);
        shown
    }
}

/// What the columns are called, or nothing if there is no such setting.
struct Names {
    /// What the model can say. The last one can be made of several.
    groups: Vec<String>,
    of: String,
    by: String,
    score: String,
}

impl Names {
    fn nodes(&self, rows: &[Row], tree: &Tree, shown: &[usize]) -> Vec<Node> {
        let all = rows[tree.order[0]].amount;
        let place = |one: usize| shown.iter().position(|other| *other == one);
        let node = |&one: &usize| {
            let row = &rows[one];
            let parent = tree.parents[one];
            let way = parent.map_or("", |parent| match tree.children[parent][..] {
                [first, _] if first == one => "yes",
                [_, _] => "no",
                _ => "",
            });
            let is_open = tree.children[one]
                .iter()
                .any(|child| place(*child).is_none());
            let below = if is_open { tree.under[one] } else { 0 };
            let mut said = Vec::new();
            if let Some(parent) = parent.filter(|_| !way.is_empty()) {
                said.push(Said::words(&rows[parent].text, way));
            }
            said.extend(match (row.amount, all.filter(|_| parent.is_some())) {
                (Some(own), Some(all)) if own <= all => Some(share(&self.of, own, all, "all")),
                (Some(own), _) => Some(Said::number(&self.of, own)),
                _ => None,
            });
            said.extend(self.certain(row));
            if below > 0 {
                said.push(Said::rows("Nodes below", below as u64));
            }
            Node {
                text: row.text.clone(),
                parent: parent.and_then(place),
                level: tree.levels[one],
                way: way.to_owned(),
                is_result: tree.children[one].is_empty(),
                series: row.series,
                says: row.says.clone().filter(|says| {
                    row.series
                        .is_some_and(|series| self.groups[series] != *says)
                }),
                amount: row.amount,
                score: row.score,
                below,
                said,
            }
        };
        shown.iter().map(node).collect()
    }

    /// What the model says here, and for how many that is true.
    fn certain(&self, row: &Row) -> Vec<Said> {
        let name = row.says.as_deref().unwrap_or(&self.score);
        let says = row.says.as_deref().map(|says| Said::words(&self.by, says));
        let sure = match (row.score, row.amount) {
            (None, _) => None,
            (Some(score), Some(all)) => Some(share(name, score * all, all, "this node")),
            (Some(score), None) => Some(Said {
                name: name.to_owned(),
                value: Val::Percent {
                    percent: score * 100.0,
                },
            }),
        };
        match sure {
            Some(sure) => vec![sure],
            None => says.into_iter().collect(),
        }
    }

    /// For how many it is right in the end, or how large it is.
    fn now(&self, rows: &[Row], tree: &Tree) -> Vec<Said> {
        let results = rows.iter().zip(&tree.children);
        let results = results.filter(|(_, children)| children.is_empty());
        let right: Option<Vec<(f64, f64)>> = results
            .map(|(row, _)| Some((row.amount? * row.score?, row.amount?)))
            .collect();
        let sum = |all: &[(f64, f64)]| {
            all.iter()
                .fold((0.0, 0.0), |(one, other), (a, b)| (one + a, other + b))
        };
        match right.as_deref().map(sum) {
            Some((right, all)) if all > 0.0 && all.is_finite() && !self.by.is_empty() => {
                let deepest = tree.levels.iter().max().copied().unwrap_or(0);
                vec![
                    share("Right", right, all, &self.of),
                    Said::rows("Questions deep", deepest as u64),
                ]
            }
            _ => vec![Said::rows("Nodes", rows.len() as u64)],
        }
    }
}

/// A score has few digits, so what it is of whole rows is not whole itself.
fn share(name: &str, own: f64, all: f64, of: &str) -> Said {
    match all.fract() == 0.0 {
        true => Said::counted(name, own.round(), all, of),
        false => Said::part(name, own, all, of),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parts::testing::{chart, close, expected, figure, numbers, why_nothing};

    const SHOW: &str = "decision_tree, node = \"node\", parent = \"parent\", text = \"asks\"";
    const ALL: &str = "decision_tree, node = \"node\", parent = \"parent\", text = \"asks\", by = \"says\", of = \"rows\", score = \"sure\"";

    fn nodes(figure: &Figure) -> &[Node] {
        match &chart(figure).marks[0] {
            Mark::Tree { nodes, .. } => nodes,
            other => panic!("{other:?}"),
        }
    }

    fn tree(rows: &str) -> String {
        format!("SELECT *, 'q' || node AS asks FROM (VALUES {rows}) AS t(node, parent)")
    }

    /// `DecisionTreeClassifier(max_depth=3)`, its `tree_` and `score`.
    #[test]
    fn it_is_the_tree_of_scikit_learn() {
        let (sql, says) = expected("decision_tree");
        let got = figure(&sql, ALL).expect("a tree");
        let own = nodes(&got);
        let shown: Vec<f64> = own.iter().map(|one| one.amount.expect("rows")).collect();
        assert_eq!(shown, numbers(&says["rows"]));
        let levels: Vec<f64> = own.iter().map(|one| one.level as f64).collect();
        assert_eq!(levels, numbers(&says["levels"]));
        let hidden = says["hidden"].as_u64().expect("a number");
        assert!(hidden > 0);
        assert_eq!(
            got.left_out,
            [format!("{hidden} nodes further down not shown")]
        );
        assert_eq!(own.iter().map(|one| one.below as u64).sum::<u64>(), hidden);
        let Val::Share { count, all, .. } = got.now[0].value else {
            panic!("{:?}", got.now)
        };
        assert!(close(count / all, says["right"].as_f64().expect("a share")));
        assert_eq!(got.now[1], Said::rows("Questions deep", 3));
    }

    #[test]
    fn the_first_of_two_is_for_yes() {
        let sql = "FROM (VALUES
            (0, NULL, 'waits long', 'Goes', 10.0, 0.6), (1, 0, NULL, 'Goes', 6, 1.0), (2, 0, NULL, 'Stays', 4, 0.75)
        ) AS t(node, parent, asks, says, rows, sure)";
        let got = figure(sql, ALL).expect("a tree");
        let own = nodes(&got);
        assert_eq!(own[1].way, "yes");
        assert_eq!(own[2].way, "no");
        assert_eq!(own[2].parent, Some(0));
        assert_eq!(
            own[2].said,
            [
                Said::words("waits long", "no"),
                Said::counted("rows", 4.0, 10.0, "all"),
                Said::counted("Stays", 3.0, 4.0, "this node"),
            ]
        );
        assert_eq!(own[0].said[0], Said::number("rows", 10.0));
        assert_eq!(got.now[0], Said::counted("Right", 9.0, 10.0, "rows"));
        assert_eq!(chart(&got).series.len(), 2);
        assert!(got.left_out.is_empty());
        // Of three, nobody knows which one is yes.
        let three = figure(&tree("(1, NULL), (2, 1), (3, 1), (4, 1)"), SHOW).expect("a tree");
        assert!(nodes(&three).iter().all(|one| one.way.is_empty()));
        assert_eq!(three.now, [Said::rows("Nodes", 4)]);
    }

    /// pandas writes 0.0 where a column has something empty too.
    #[test]
    fn a_node_can_be_a_number_with_a_point() {
        let sql = "SELECT i AS node, CASE WHEN i > 0 THEN 0.0::DOUBLE END AS parent, 'q' AS asks FROM range(3) AS r(i)";
        assert_eq!(nodes(&figure(sql, SHOW).expect("a tree")).len(), 3);
    }

    #[test]
    fn what_is_no_tree_says_where() {
        for (rows, says) in [
            (
                "(1, NULL), (2, 1), (2, 1)",
                "`node` in `t` has `2` more than once",
            ),
            (
                "(1, NULL), (2, 7)",
                "`parent` in `t` says `7` for the node `2`, and there is no such node",
            ),
            (
                "(1, NULL), (2, NULL)",
                "`parent` in `t` is empty for `1` and for `2`",
            ),
            ("(1, 1)", "`parent` in `t` goes in a circle: from `1`"),
            ("(1, 2), (2, 1)", "goes in a circle: from `1`"),
            (
                "(0, NULL), (1, 0), (5, 7), (6, 5), (7, 6)",
                "goes in a circle: from `5`",
            ),
        ] {
            let why = figure(&tree(rows), SHOW).expect_err(rows);
            assert!(why.contains(says), "{why}");
        }
        for (n, c, says) in [
            (
                "-1",
                "1",
                "`rows` in `t` has -1, and no node can have less than 0",
            ),
            (
                "1",
                "85",
                "`sure` in `t` has 85, and a part of the rows is from 0 to 1",
            ),
        ] {
            let sql = format!(
                "SELECT 1 AS node, NULL AS parent, 'q' AS asks, 'a' AS says, {n} AS rows, {c} AS sure"
            );
            let why = figure(&sql, ALL).expect_err(says);
            assert!(why.contains(says), "{why}");
        }
    }

    #[test]
    fn little_and_much_data_is_said() {
        for sql in [
            "SELECT 1 AS node, 1 AS parent, 'q' AS asks WHERE false",
            "SELECT NULL AS node, NULL AS parent, 'q' AS asks",
        ] {
            let got = figure(sql, SHOW).expect(sql);
            assert!(why_nothing(&got).contains("no row has a node"));
        }
        let alone = figure("SELECT 1 AS node, NULL AS parent, NULL AS asks", SHOW).expect("one");
        assert!(nodes(&alone)[0].is_result);
        // One below the other, as deep as there is room.
        let deep = |many: u32| {
            format!(
                "SELECT i AS node, CASE WHEN i > 0 THEN i - 1 END AS parent, repeat('w', 3000) AS asks FROM range({many}) AS r(i)"
            )
        };
        let got = figure(&deep(10_000), SHOW).expect("a deep tree");
        assert_eq!(nodes(&got).len(), 3);
        assert_eq!(nodes(&got)[2].below, 9997);
        assert_eq!(got.left_out, ["9,997 nodes further down not shown"]);
        let why = figure(&deep(10_001), SHOW).expect_err("too many");
        assert!(
            why.starts_with("`t` has 10,001 nodes, and there is room for 10,000. "),
            "{why}"
        );
        // More beside each other than have room.
        let wide = "SELECT i AS node, CASE WHEN i > 0 THEN 0 END AS parent, 'q' AS asks FROM range(8) AS r(i) UNION ALL SELECT NULL, 0, 'q'";
        let got = figure(wide, SHOW).expect("a wide tree");
        assert_eq!(nodes(&got).len(), 1);
        assert_eq!(
            got.left_out,
            [
                "1 row without a node left out",
                "7 nodes further down not shown"
            ]
        );
    }

    #[test]
    fn a_result_of_many_says_its_own_answer() {
        let sql = "SELECT i AS node, CASE WHEN i > 0 THEN (i - 1) // 6 END AS parent, 'q' AS asks,
                          CASE WHEN i > 0 THEN 'answer ' || i END AS says, 1 AS rows, 1 AS sure
                   FROM range(7) AS r(i)";
        let got = figure(sql, ALL).expect("a tree");
        let own = nodes(&got);
        assert_eq!(chart(&got).series[4].name, "2 others");
        for (i, node) in own.iter().enumerate().skip(1) {
            let of_several = (i > 4).then(|| format!("answer {i}"));
            assert_eq!(
                (node.series, &node.says),
                (Some((i - 1).min(4)), &of_several)
            );
        }
    }
}
